//! The time with the headset on: its events, its controllers, and a picture for each eye
//! as often as it asks.
use crate::paint::Painter;
use crate::view::{Choice, Eye, Stand};
use crate::{Head, Link, Mark, State, Surface, Trouble, lock, runtime, vulkan};
use glam::{Quat, Vec3};
use openxr as xr;
use std::time::{Duration, Instant};

const BOTH_EYES: xr::ViewConfigurationType = xr::ViewConfigurationType::PRIMARY_STEREO;
/// The runtime is asked for news this often while nothing is shown.
const IDLE: Duration = Duration::from_millis(50);
/// Told to end, the runtime has this long to say goodbye.
const GOODBYE: Duration = Duration::from_secs(3);
/// The app hears of the head's turns this often at most, and from this turn on (degrees).
const TELL_EVERY: Duration = Duration::from_millis(100);
const TELL_FROM_DEG: f64 = 0.5;
/// One picture goes dark and the next comes up within this (seconds): gliding from place
/// to place makes many people sick.
const DARKEN_S: f64 = 0.12;
const BRIGHTEN_S: f64 = 0.2;
/// A long pause between two pictures counts as this much (seconds).
const LONGEST_STEP_S: f64 = 0.1;

fn other(error: impl std::fmt::Display) -> Trouble {
    Trouble::Other(error.to_string())
}

pub(crate) fn run(link: &Link, wake: &dyn Fn()) -> Result<(), Trouble> {
    let entry = runtime::open()?;
    let offered = entry.enumerate_extensions().map_err(other)?;
    if !offered.khr_vulkan_enable2 {
        return Err(other("the headset's software cannot work with Vulkan"));
    }
    let mut extensions = xr::ExtensionSet::default();
    extensions.khr_vulkan_enable2 = true;
    let app = xr::ApplicationInfo {
        application_name: "GlobeCraft",
        application_version: 1,
        engine_name: "GlobeCraft",
        engine_version: 1,
        api_version: xr::Version::new(1, 0, 0),
    };
    let instance =
        entry
            .create_instance(&app, &extensions, &[], &())
            .map_err(|error| match error {
                // What runtimes answer whose service does not run.
                xr::sys::Result::ERROR_RUNTIME_UNAVAILABLE
                | xr::sys::Result::ERROR_RUNTIME_FAILURE => Trouble::NoHeadset,
                error => other(error),
            })?;
    let system = instance
        .system(xr::FormFactor::HEAD_MOUNTED_DISPLAY)
        .map_err(|error| match error {
            xr::sys::Result::ERROR_FORM_FACTOR_UNAVAILABLE
            | xr::sys::Result::ERROR_FORM_FACTOR_UNSUPPORTED => Trouble::NoHeadset,
            error => other(error),
        })?;
    if let Ok(about) = instance.properties() {
        let named = instance
            .system_properties(system)
            .map(|system| system.system_name);
        globecraft_data::log_line!(
            "Headset: {} on {} {}",
            named.unwrap_or_default(),
            about.runtime_name,
            about.runtime_version
        );
    }
    let gpu = vulkan::open(&instance, system)?;
    // SAFETY: the device was made by this runtime for this system and lives longer than
    // the session: `Shown` and `session` go first (declared later).
    let (session, waiter, stream) =
        unsafe { instance.create_session::<xr::Vulkan>(system, &gpu.session) }.map_err(other)?;
    let mut shown = Shown::new(&instance, system, session, waiter, stream, &gpu)?;
    let result = shown.run(link, wake);
    // Nothing may still draw when the images go.
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    drop(shown);
    let _ = gpu.device.poll(wgpu::PollType::wait_indefinitely());
    result
}

/// What the controllers do here.
struct Hands {
    set: xr::ActionSet,
    go: xr::Action<bool>,
    leave: xr::Action<bool>,
    turn: xr::Action<f32>,
    aim: xr::Action<xr::Posef>,
    /// Left and right.
    paths: [xr::Path; 2],
    spaces: [xr::Space; 2],
    /// The hand used last.
    used: usize,
}

/// What they do now.
#[derive(Default)]
struct Told {
    hand: Option<(Vec3, Quat)>,
    go: bool,
    leave: bool,
    turn: f32,
}

impl Hands {
    fn new(instance: &xr::Instance, session: &xr::Session<xr::Vulkan>) -> xr::Result<Self> {
        let paths = [
            instance.string_to_path("/user/hand/left")?,
            instance.string_to_path("/user/hand/right")?,
        ];
        let set = instance.create_action_set("street_view", "Street view", 0)?;
        let go = set.create_action::<bool>("go", "Go on", &paths)?;
        let leave = set.create_action::<bool>("leave", "Leave", &[])?;
        let turn = set.create_action::<f32>("turn", "Turn", &[])?;
        let aim = set.create_action::<xr::Posef>("aim", "Point", &paths)?;
        // Controllers this does not name are made to act like the first by the runtime.
        for (profile, goes, leaves, stick) in [
            (
                "khr/simple_controller",
                &["select/click"][..],
                &["left/input/menu/click", "right/input/menu/click"][..],
                false,
            ),
            (
                "oculus/touch_controller",
                &["trigger/value"],
                &["left/input/menu/click", "right/input/b/click"],
                true,
            ),
            (
                "valve/index_controller",
                &["trigger/click"],
                &["left/input/b/click", "right/input/b/click"],
                true,
            ),
            (
                "htc/vive_controller",
                &["trigger/click"],
                &["left/input/menu/click", "right/input/menu/click"],
                false,
            ),
            (
                "microsoft/motion_controller",
                &["trigger/value"],
                &["left/input/menu/click", "right/input/menu/click"],
                true,
            ),
        ] {
            let path = |text: String| instance.string_to_path(&text);
            let mut bindings = Vec::new();
            for hand in ["left", "right"] {
                let input = |part: &str| path(format!("/user/hand/{hand}/input/{part}"));
                for part in goes {
                    bindings.push(xr::Binding::new(&go, input(part)?));
                }
                bindings.push(xr::Binding::new(&aim, input("aim/pose")?));
                if stick {
                    bindings.push(xr::Binding::new(&turn, input("thumbstick/x")?));
                }
            }
            for part in leaves {
                bindings.push(xr::Binding::new(
                    &leave,
                    path(format!("/user/hand/{part}"))?,
                ));
            }
            let profile = path(format!("/interaction_profiles/{profile}"))?;
            if let Err(error) = instance.suggest_interaction_profile_bindings(profile, &bindings) {
                globecraft_data::log_line!("The headset's software refused controls: {error}");
            }
        }
        session.attach_action_sets(&[&set])?;
        let space = |path| aim.create_space(session, path, xr::Posef::IDENTITY);
        let spaces = [space(paths[0])?, space(paths[1])?];
        Ok(Self {
            set,
            go,
            leave,
            turn,
            aim,
            paths,
            spaces,
            used: 1,
        })
    }

    fn ask(
        &mut self,
        session: &xr::Session<xr::Vulkan>,
        room: &xr::Space,
        time: xr::Time,
    ) -> xr::Result<Told> {
        session.sync_actions(&[xr::ActiveActionSet::new(&self.set)])?;
        let mut there = [false; 2];
        let mut told = Told::default();
        for (hand, path) in self.paths.iter().enumerate() {
            there[hand] = self.aim.is_active(session, *path)?;
            if self.go.state(session, *path)?.current_state {
                told.go = true;
                self.used = hand;
            }
        }
        if !there[self.used] && there[1 - self.used] {
            self.used = 1 - self.used;
        }
        if there[self.used] {
            let found = self.spaces[self.used].locate(room, time)?;
            let known =
                xr::SpaceLocationFlags::POSITION_VALID | xr::SpaceLocationFlags::ORIENTATION_VALID;
            told.hand = (found.location_flags.contains(known)).then(|| pose(&found.pose));
        }
        told.leave = self.leave.state(session, xr::Path::NULL)?.current_state;
        told.turn = self.turn.state(session, xr::Path::NULL)?.current_state;
        Ok(told)
    }
}

fn pose(pose: &xr::Posef) -> (Vec3, Quat) {
    let (at, turned) = (pose.position, pose.orientation);
    let turned = Quat::from_xyzw(turned.x, turned.y, turned.z, turned.w);
    // A runtime that does not know yet may give all zeros.
    let turned = if turned.length_squared() > 0.5 {
        turned.normalize()
    } else {
        Quat::IDENTITY
    };
    (Vec3::new(at.x, at.y, at.z), turned)
}

/// A headset with everything it needs, in the order it goes away.
struct Shown {
    /// Each image of the runtime with a view for each eye.
    images: Vec<[wgpu::TextureView; 2]>,
    painter: Painter,
    chain: xr::Swapchain<xr::Vulkan>,
    size: xr::Extent2Di,
    hands: Hands,
    room: xr::Space,
    head: xr::Space,
    stream: xr::FrameStream<xr::Vulkan>,
    waiter: xr::FrameWaiter,
    session: xr::Session<xr::Vulkan>,
    instance: xr::Instance,
    blend: xr::EnvironmentBlendMode,
    device: wgpu::Device,
    queue: wgpu::Queue,

    /// How the surroundings stand, once the wearer's head is found.
    stand: Option<Stand>,
    choice: Choice,
    marks: Vec<Mark>,
    /// The next pictures, which wait until it is dark.
    next: Vec<Surface>,
    shine: f64,
}

impl Shown {
    fn new(
        instance: &xr::Instance,
        system: xr::SystemId,
        session: xr::Session<xr::Vulkan>,
        waiter: xr::FrameWaiter,
        stream: xr::FrameStream<xr::Vulkan>,
        gpu: &vulkan::Gpu,
    ) -> Result<Self, Trouble> {
        let views =
            (instance.enumerate_view_configuration_views(system, BOTH_EYES)).map_err(other)?;
        if views.len() != 2 {
            return Err(other("the headset does not have two eyes"));
        }
        let most = gpu.device.limits().max_texture_dimension_2d;
        let largest = |size: fn(&xr::ViewConfigurationView) -> u32| {
            views.iter().map(size).max().unwrap_or(0).clamp(1, most)
        };
        let width = largest(|view| view.recommended_image_rect_width);
        let height = largest(|view| view.recommended_image_rect_height);
        let formats = session.enumerate_swapchain_formats().map_err(other)?;
        let (raw_format, format) = [
            (
                ash::vk::Format::R8G8B8A8_SRGB,
                wgpu::TextureFormat::Rgba8UnormSrgb,
            ),
            (
                ash::vk::Format::B8G8R8A8_SRGB,
                wgpu::TextureFormat::Bgra8UnormSrgb,
            ),
        ]
        .map(|(raw, format)| (raw.as_raw() as u32, format))
        .into_iter()
        .find(|(raw, _)| formats.contains(raw))
        .ok_or_else(|| other("the headset takes no pictures in sRGB"))?;
        let chain = session
            .create_swapchain(&xr::SwapchainCreateInfo {
                create_flags: xr::SwapchainCreateFlags::EMPTY,
                usage_flags: xr::SwapchainUsageFlags::COLOR_ATTACHMENT,
                format: raw_format,
                sample_count: 1,
                width,
                height,
                face_count: 1,
                array_size: 2,
                mip_count: 1,
            })
            .map_err(other)?;
        let descriptor = wgpu::TextureDescriptor {
            label: Some("headset"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 2,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        };
        let mut images = Vec::new();
        for image in chain.enumerate_images().map_err(other)? {
            // SAFETY: the runtime made the image like this, on this device; `images` go
            // before `chain`.
            let texture = unsafe { vulkan::image(&gpu.device, image, &descriptor) }?;
            images.push([0, 1].map(|eye| {
                texture.create_view(&wgpu::TextureViewDescriptor {
                    label: Some("eye"),
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: eye,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            }));
        }
        let space = |kind| session.create_reference_space(kind, xr::Posef::IDENTITY);
        // The runtime names what it likes best first.
        let blend = (instance.enumerate_environment_blend_modes(system, BOTH_EYES))
            .map_err(other)?
            .first()
            .copied()
            .unwrap_or(xr::EnvironmentBlendMode::OPAQUE);
        Ok(Self {
            images,
            painter: Painter::new(&gpu.device, &gpu.queue, format),
            chain,
            size: xr::Extent2Di {
                width: width as i32,
                height: height as i32,
            },
            hands: Hands::new(instance, &session).map_err(other)?,
            room: space(xr::ReferenceSpaceType::LOCAL).map_err(other)?,
            head: space(xr::ReferenceSpaceType::VIEW).map_err(other)?,
            stream,
            waiter,
            session,
            instance: instance.clone(),
            blend,
            device: gpu.device.clone(),
            queue: gpu.queue.clone(),
            stand: None,
            choice: Choice::default(),
            marks: Vec::new(),
            next: Vec::new(),
            shine: 0.0,
        })
    }

    fn run(&mut self, link: &Link, wake: &dyn Fn()) -> Result<(), Trouble> {
        let mut events = xr::EventDataBuffer::new();
        let mut running = false;
        let mut leaving: Option<Instant> = None;
        let mut before = Instant::now();
        let mut told: Option<(Instant, Head)> = None;
        loop {
            while let Some(event) = self.instance.poll_event(&mut events).map_err(other)? {
                match event {
                    xr::Event::SessionStateChanged(changed) => match changed.state() {
                        xr::SessionState::READY => {
                            self.session.begin(BOTH_EYES).map_err(other)?;
                            running = true;
                            lock(link).state = State::Shown;
                            wake();
                        }
                        xr::SessionState::STOPPING => {
                            self.session.end().map_err(other)?;
                            running = false;
                        }
                        xr::SessionState::EXITING => return Ok(()),
                        xr::SessionState::LOSS_PENDING => {
                            return Err(other("the headset is gone"));
                        }
                        _ => {}
                    },
                    xr::Event::InstanceLossPending(_) => {
                        return Err(other("the headset's software ended"));
                    }
                    _ => {}
                }
            }
            if leaving.is_none() && lock(link).stop {
                if !running {
                    return Ok(());
                }
                self.session.request_exit().map_err(other)?;
                leaving = Some(Instant::now());
            }
            if leaving.is_some_and(|since| since.elapsed() > GOODBYE) {
                return Ok(());
            }
            if !running {
                std::thread::sleep(IDLE);
                before = Instant::now();
                continue;
            }
            let frame = self.waiter.wait().map_err(other)?;
            self.stream.begin().map_err(other)?;
            let secs = before.elapsed().as_secs_f64().min(LONGEST_STEP_S);
            before = Instant::now();
            let time = frame.predicted_display_time;
            let head = self.look(time)?;
            self.take(link, head, secs);
            if let (Some(stand), Some((_, turned))) = (self.stand, head) {
                let looks = stand.head(turned);
                let went = self.act(link, looks, time, secs)?;
                let news = told.is_none_or(|(at, before)| {
                    let turn =
                        (looks.bearing_deg - before.bearing_deg + 180.0).rem_euclid(360.0) - 180.0;
                    let moved = turn.abs().max((looks.pitch_deg - before.pitch_deg).abs());
                    at.elapsed() >= TELL_EVERY && moved >= TELL_FROM_DEG
                });
                if news || went {
                    told = Some((Instant::now(), looks));
                    lock(link).head = Some(looks);
                    wake();
                }
            }
            if frame.should_render {
                self.draw(time)?;
            } else {
                (self.stream.end(time, self.blend, &[])).map_err(other)?;
            }
            let _ = self.device.poll(wgpu::PollType::Poll);
        }
    }

    /// Where the head is and how it is turned.
    fn look(&self, time: xr::Time) -> Result<Option<(Vec3, Quat)>, Trouble> {
        let found = self.head.locate(&self.room, time).map_err(other)?;
        let known = xr::SpaceLocationFlags::ORIENTATION_VALID;
        Ok((found.location_flags.contains(known)).then(|| pose(&found.pose)))
    }

    /// Takes what the app put there, as far as it is the time for it.
    fn take(&mut self, link: &Link, head: Option<(Vec3, Quat)>, secs: f64) {
        let mut shared = lock(link);
        if shared.renewed {
            shared.renewed = false;
            self.next = std::mem::take(&mut shared.surfaces);
        } else if self.next.is_empty() {
            for surface in std::mem::take(&mut shared.surfaces) {
                self.painter.add(&surface);
            }
        } else {
            self.next.append(&mut shared.surfaces);
        }
        if self.next.is_empty() {
            self.shine = (self.shine + secs / BRIGHTEN_S).min(1.0);
        } else {
            self.shine -= secs / DARKEN_S;
            let Some((at, turned)) = head else { return };
            if self.shine <= 0.0 || !self.painter.shows() {
                self.shine = 0.0;
                self.painter.clear();
                self.marks.clear();
                self.choice.begin_again();
                for surface in std::mem::take(&mut self.next) {
                    self.painter.add(&surface);
                }
                // Each photo is seen from where it was taken, wherever one has walked to.
                let turned_anew = shared.ahead_deg.take();
                let stand = match (self.stand, turned_anew) {
                    (Some(stand), None) => stand,
                    (_, ahead) => Stand::facing(at, turned, ahead.unwrap_or_default()),
                };
                self.stand = Some(Stand {
                    middle: at,
                    ..stand
                });
            }
        }
        if self.next.is_empty() && shared.marks_renewed {
            shared.marks_renewed = false;
            self.marks.clone_from(&shared.marks);
        }
    }

    /// What the wearer does; whether a way was chosen.
    fn act(
        &mut self,
        link: &Link,
        looks: Head,
        time: xr::Time,
        secs: f64,
    ) -> Result<bool, Trouble> {
        let told = (self.hands.ask(&self.session, &self.room, time)).map_err(other)?;
        if told.leave {
            lock(link).stop = true;
        }
        let Some(stand) = &mut self.stand else {
            return Ok(false);
        };
        stand.ahead_deg += self.choice.turn(told.turn);
        let below_m = self.marks.first().map_or(0.0, |mark| mark.below_m as f32);
        let hand = (told.hand).map(|(at, turned)| stand.pointed(at, turned, below_m));
        let marks: &[Mark] = if self.next.is_empty() {
            &self.marks
        } else {
            &[]
        };
        let went = (self.choice).next(marks, looks, hand, told.go, secs);
        self.painter.set_marks(&self.marks, self.choice.meant);
        if let Some(index) = went {
            lock(link).went = Some(self.marks[index].bearing_deg);
            // Until the next photo is there nothing else is to be chosen.
            self.marks.clear();
            self.choice.begin_again();
        }
        Ok(went.is_some())
    }

    fn draw(&mut self, time: xr::Time) -> Result<(), Trouble> {
        let (_, views) = (self.session.locate_views(BOTH_EYES, time, &self.room)).map_err(other)?;
        let image = self.chain.acquire_image().map_err(other)? as usize;
        self.chain
            .wait_image(xr::Duration::INFINITE)
            .map_err(other)?;
        let stand = self.stand.unwrap_or_default();
        let mut encoder = self.device.create_command_encoder(&Default::default());
        for (index, view) in views.iter().take(2).enumerate() {
            let (at, turned) = pose(&view.pose);
            let sees = view.fov;
            let sees = [
                sees.angle_left,
                sees.angle_right,
                sees.angle_up,
                sees.angle_down,
            ];
            let eye = Eye {
                at,
                turned,
                sees: sees.map(f32::tan),
            };
            let target = &self.images[image][index];
            let seen = stand.seen_by(&eye);
            (self.painter).draw(
                &mut encoder,
                index,
                target,
                seen,
                self.shine.clamp(0.0, 1.0) as f32,
            );
        }
        self.queue.submit([encoder.finish()]);
        self.chain.release_image().map_err(other)?;
        let whole = xr::Rect2Di {
            offset: xr::Offset2Di { x: 0, y: 0 },
            extent: self.size,
        };
        let parts: Vec<_> = (views.iter().take(2).enumerate())
            .map(|(eye, view)| {
                xr::CompositionLayerProjectionView::new()
                    .pose(view.pose)
                    .fov(view.fov)
                    .sub_image(
                        xr::SwapchainSubImage::new()
                            .swapchain(&self.chain)
                            .image_array_index(eye as u32)
                            .image_rect(whole),
                    )
            })
            .collect();
        let layer = xr::CompositionLayerProjection::new()
            .space(&self.room)
            .views(&parts);
        (self.stream.end(time, self.blend, &[&layer])).map_err(other)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Corner, Headset, Mark, Picture, State, Surface};
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    /// The whole way with a real runtime, or Monado's pretended headset:
    /// `SIMULATED_ENABLE=1 XRT_COMPOSITOR_NULL=1 monado-service`, then
    /// `XR_RUNTIME_JSON=…/openxr_monado.json cargo test -p globecraft-headset -- --ignored`.
    #[test]
    #[ignore = "needs an OpenXR runtime with a headset"]
    fn a_headset_shows_a_picture_and_goes_where_one_looks() {
        let headset = Headset::start(90.0, || ());
        // A room of one colour around.
        let corners = [-1.0_f32, 1.0]
            .into_iter()
            .flat_map(|x| [-1.0_f32, 1.0].map(move |y| [x, y]))
            .flat_map(|[x, y]| [-1.0_f32, 1.0].map(move |z| [x * 9.0, y * 9.0, z * 9.0]))
            .map(|at| Corner {
                at,
                place: [0.5, 0.5],
            });
        headset.show(
            Surface {
                picture: Picture {
                    width: 1,
                    height: 1,
                    rgba: Arc::new(vec![90, 120, 160, 255]),
                },
                corners: corners.collect(),
                triangles: vec![
                    0, 1, 3, 0, 3, 2, 4, 5, 7, 4, 7, 6, 0, 1, 5, 0, 5, 4, 2, 3, 7, 2, 7, 6, 0, 2,
                    6, 0, 6, 4, 1, 3, 7, 1, 7, 5,
                ],
                round: None,
            },
            None,
        );
        // Straight ahead at the start, all around it in case the head sways.
        headset.set_marks(
            (0..60)
                .map(|step| Mark {
                    bearing_deg: f64::from(step) * 6.0,
                    metres: 5.0,
                    below_m: 0.0,
                })
                .collect(),
        );
        let began = Instant::now();
        let mut head = None;
        let mut went = None;
        while began.elapsed() < Duration::from_secs(20) && went.is_none() {
            std::thread::sleep(Duration::from_millis(50));
            if let State::Ended(why) = headset.state() {
                panic!("it ended: {why:?}");
            }
            head = head.or(headset.head());
            went = headset.went();
        }
        eprintln!(
            "first look {head:?}, went {went:?} after {:?}",
            began.elapsed()
        );
        assert_eq!(headset.state(), State::Shown);
        assert!((head.unwrap().bearing_deg - 90.0).abs() < 30.0);
        assert!(went.is_some());
        headset.close(Duration::from_secs(5));
    }

    #[test]
    fn without_a_headset_it_says_so_and_ends() {
        if super::runtime::open().is_ok() {
            return;
        }
        let headset = Headset::start(0.0, || ());
        let began = Instant::now();
        while !matches!(headset.state(), State::Ended(Some(_))) {
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "{:?}",
                headset.state()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        headset.close(Duration::from_secs(1));
    }
}
