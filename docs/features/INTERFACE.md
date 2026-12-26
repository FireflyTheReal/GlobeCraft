# Interface

GlobeCraft's window follows the layout of [RustGIS](https://github.com/opengeos/RustGIS)
(Apache-2.0; see [CREDITS.md](../../CREDITS.md)):

| Area | What it holds |
| --- | --- |
| Header | File, Quick Access Toolbar (Undo, Redo, Screenshot), the place search and **Command Search** (Ctrl/⌘+K); Open KML and Save stay in the File menu. Windows and Linux keep their native title bar with the system's own minimize, maximize/restore and close. macOS keeps its native traffic lights at the left. The window title stays **GlobeCraft** and is not drawn in the merged header |
| Ribbon | **File** menu, then the tabs Explore, Map, Live, Space and View. Each group shows a few of its tools; the ▾ at its title lists all of them, and the ⋮ of a row pins one to the ribbon (`ui.ribbon.pin`; the defaults: `tools::MENU_ONLY` and `tools::EXTRAS`). Double-click a tab (or Ctrl+F1) to collapse the ribbon; a collapsed ribbon opens over the globe when a tab is clicked |
| Side pane | One pane, on the right of the globe by default or on the left (`ui.pane.side`, the chevron at the end of its tabs, or its right-click menu). Its tabs: **Layers** (basemap and every layer as a table of contents with status and credits), **Places** (the KML tree; it can be pinned below the other tabs), **AI Assistant**, **Measure**, **Legend**, **Explorer**, and the details of a selected **flight**, **satellite** or point (**What's here**), which open as a tab with the selection and clear it when closed. Tabs close with their ✕ and are dragged along the header to reorder them (`ui.pane.moveTab`); when their names do not fit they show as icons |
| Globe | The renderer, the navigator (rotation ring, move pad, zoom slider), scale bar and credits |
| Status bar | Cursor and centre coordinates (click to copy), camera altitude (click to type one), heading (click for north up), status messages, updates and tile loading |

On macOS the header is also the title bar: the native traffic lights stay at the left and
the header starts after them (in fullscreen, where macOS hides them, the header uses the
full width); dragging empty header space moves the window, and a double-click zooms or
restores it. Windows and Linux keep the operating system's own title bar, buttons, window
drag and resize borders (under Wayland, compositors without server-side decorations get
winit's client-side ones). The window title stays **GlobeCraft** for Mission Control, the
taskbar and window lists.

The theme follows the system, or Settings › Theme. Pane widths, the open panes, the ribbon
tab and whether it is collapsed are saved in `settings.json` (`sidebar` and `workspace`).

## Commands

Every action is a command with an id and JSON parameters, listed in
`crates/globecraft-core/src/commands.rs`. Ribbon buttons, the File menu, macOS menus, keyboard
shortcuts, the context menu, game controllers, Command Search and the AI assistant all run
commands through `App::run`, so each action has a single implementation and the same
enabled/checked state everywhere.

Command Search lists every command that needs no values, every layer, basemap and world.
When nothing matches, Enter hands the words to the AI assistant.

## Layers

Map layers have stable codes (`globecraft_core::layers::MapLayer`) shared by the ribbon,
the Layers pane, persistence and the assistant. Their visibility, the basemap and terrain
exaggeration are now remembered between launches (`settings.json` › `layers`); the stars,
cinematic sky and grid labels keep their earlier fields (`sky`, `grid_numbers`). Live feeds
(radar, clouds, aircraft, vessels, satellites, roads, traffic) start hidden on every launch,
as before, so opening GlobeCraft never contacts those services unasked.

## Terrain occlusion and hover details

When relief is drawn in a tilted view, ridges and islands hide overlays the same way they
hide the imagery: borders break into visible runs, and roads, railways, ferries, airports,
rivers, parks, place and peak markers, AIS ships, placemarks and satellite subpoints are
not drawn where the terrain is in front of them. Ships stay on the sea surface but can be
hidden by land. The exact top-down view skips this test.

Hovering a live object or place shows the fields its source publishes, in the selected
language:

| Object | Hover details |
| --- | --- |
| Aircraft | Callsign or hex, altitude, speed, heading, vertical rate (climb, descent or level) and report age |
| Ship | Name, MMSI, AIS vessel type, destination, length × beam, draught, position, course, speed and report age |
| Satellite | Name, NORAD id, orbital period, mean altitude and inclination |
| Airport | IATA and ICAO codes and the airport class (international, public, regional, military, private) |
| Place, water or park | Name and OpenMapTiles class |
| Peak | Name and elevation |

A field the source did not send shows as `—`.
