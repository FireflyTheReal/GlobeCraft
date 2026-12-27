"""Fits the orbits of `crates/globecraft-core/src/planets.rs` to JPL Horizons.

Run: python3 scripts/moon_orbits.py FOLDER [NUMBER ...]

NUMBER are the moons to fit (as below), all of them without any. FOLDER keeps the places Horizons told (planet-centred, ICRF, 2005 to 2045), fetched when
missing. Prints how far off each orbit is and the lines of the table. Needs numpy, scipy."""
import json, math, os, sys, time, urllib.parse, urllib.request
import numpy as np
from scipy.optimize import least_squares

# Horizons' number, planet, period (days; Triton goes backwards), radius (km), magnitude at
# 1 au from the Sun and from the Earth.
MOONS = {
    501: ("Io", "Jupiter", 1.769137786, 1821.6, -1.68),
    502: ("Europa", "Jupiter", 3.551181041, 1560.8, -1.41),
    503: ("Ganymede", "Jupiter", 7.15455296, 2631.2, -2.09),
    504: ("Callisto", "Jupiter", 16.6890184, 2410.3, -1.05),
    601: ("Mimas", "Saturn", 0.942421813, 198.2, 3.3),
    602: ("Enceladus", "Saturn", 1.370217855, 252.1, 2.2),
    603: ("Tethys", "Saturn", 1.887802160, 531.1, 0.7),
    604: ("Dione", "Saturn", 2.736914742, 561.4, 0.88),
    605: ("Rhea", "Saturn", 4.517500436, 763.5, 0.16),
    606: ("Titan", "Saturn", 15.945420, 2574.7, -1.28),
    608: ("Iapetus", "Saturn", 79.3215, 734.3, 1.6),
    705: ("Miranda", "Uranus", 1.413479, 235.8, 3.6),
    701: ("Ariel", "Uranus", 2.520379, 578.9, 1.45),
    702: ("Umbriel", "Uranus", 4.144177, 584.7, 2.1),
    703: ("Titania", "Uranus", 8.705872, 788.4, 1.02),
    704: ("Oberon", "Uranus", 13.463239, 761.4, 1.23),
    801: ("Triton", "Neptune", -5.876854, 1353.4, -1.24),
    401: ("Phobos", "Mars", 0.318910, 11.1, 11.8),
    402: ("Deimos", "Mars", 1.262441, 6.2, 12.89),
    607: ("Hyperion", "Saturn", 21.2766, 135.0, 4.63),
    609: ("Phoebe", "Saturn", -550.31, 106.5, 6.89),
    618: ("Pan", "Saturn", 0.5750, 14.0, 9.0),
    635: ("Daphnis", "Saturn", 0.5940798, 3.8, 11.8),
    615: ("Atlas", "Saturn", 0.6019, 14.9, 8.4),
    616: ("Prometheus", "Saturn", 0.612986, 42.8, 6.4),
    617: ("Pandora", "Saturn", 0.628804, 40.0, 6.4),
    611: ("Epimetheus", "Saturn", 0.694335, 58.3, 5.4),
    610: ("Janus", "Saturn", 0.694590, 89.0, 4.4),
    613: ("Telesto", "Saturn", 1.887802, 12.3, 8.9),
    614: ("Calypso", "Saturn", 1.887803, 9.5, 9.1),
    612: ("Helene", "Saturn", 2.736915, 18.1, 8.4),
}
# Horizons knows this one's way only so long.
UNTIL = {635: ("2018-01-16", "787 m")}
AGENT = "GlobeCraft data build (https://github.com/FireflyTheReal/GlobeCraft)"
FOLDER = sys.argv[1]


def places(moon):
    path = os.path.join(FOLDER, f"v{moon}.txt")
    if not os.path.exists(path):
        until, step = UNTIL.get(moon, ("2045-01-01", "2413 m"))
        asked = {
            "format": "text", "OBJ_DATA": "'NO'", "MAKE_EPHEM": "'YES'", "COMMAND": f"'{moon}'",
            "EPHEM_TYPE": "'VECTORS'", "CENTER": f"'500@{moon // 100}99'", "START_TIME": "'2005-01-01'",
            "STOP_TIME": f"'{until}'", "STEP_SIZE": f"'{step}'", "VEC_TABLE": "'1'", "REF_PLANE": "'FRAME'",
            "REF_SYSTEM": "'ICRF'", "CSV_FORMAT": "'YES'", "OUT_UNITS": "'KM-S'", "TIME_TYPE": "'TDB'",
        }
        address = "https://ssd.jpl.nasa.gov/api/horizons.api?" + urllib.parse.urlencode(asked)
        request = urllib.request.Request(address, headers={"User-Agent": AGENT})
        open(path, "wb").write(urllib.request.urlopen(request, timeout=180).read())
        time.sleep(1.5)
    text = open(path).read()
    rows = [line.split(",") for line in text[text.index("$$SOE") + 6 : text.index("$$EOE")].strip().split("\n")]
    return np.array([float(row[0]) - 2451545.0 for row in rows]), np.array([[float(v) for v in row[2:5]] for row in rows])


def frame(p):  # pole -> node on ICRF equator axes
    z=np.array(p)/np.linalg.norm(p); x=np.cross([0,0,1],z); x/=np.linalg.norm(x); return np.array([x,np.cross(z,x),z])
def kepler(M,e):
    E=M+e*np.sin(M)
    for _ in range(5): E=E-(E-e*np.sin(E)-M)/(1-e*np.cos(E))
    return E
def model(q,t,extra):
    a,lam,n,h0,e,wd,i,O,Od,al,de=q[:11]
    F=frame([np.cos(de)*np.cos(al),np.cos(de)*np.sin(al),np.sin(de)])
    L=lam+n*t
    for k in range(extra): A,om,ph=q[11+3*k:14+3*k]; L=L+A*np.sin(om*t+ph)
    w=h0+wd*t; M=L-w; E=kepler(M,e); nu=2*np.arctan2(np.sqrt(1+e)*np.sin(E/2),np.sqrt(1-e)*np.cos(E/2)); r=a*(1-e*np.cos(E))
    o=O+Od*t; u=nu+w-o
    x=r*(np.cos(o)*np.cos(u)-np.sin(o)*np.sin(u)*np.cos(i)); y=r*(np.sin(o)*np.cos(u)+np.cos(o)*np.sin(u)*np.cos(i)); z=r*np.sin(u)*np.sin(i)
    return np.stack([x,y,z],1)@F
def scan(t,s,ws):  # complex amplitude by frequency, s complex or real
    best=(0,0,0)
    for w in ws:
        c=np.mean(s*np.exp(-1j*w*t))
        if abs(c)>best[0]: best=(abs(c),w,np.angle(c))
    return best


def turn(angle):
    return math.atan2(math.sin(angle), math.cos(angle))


def told(value):
    return repr(float("%.10g" % value))


ONLY = [int(number) for number in sys.argv[2:]] or MOONS
for m, (name, planet, p, radius, brightness) in ((m, MOONS[m]) for m in ONLY):
    t,r=places(m); n=2*np.pi/abs(p)
    _,_,V=np.linalg.svd(r,full_matrices=False); z=V[2]
    # the sense: moves by +n
    F=frame(z); q=r@F.T; ph=np.arctan2(q[:,1],q[:,0]); 
    if abs(np.mean(np.exp(1j*(ph-n*t))))<abs(np.mean(np.exp(1j*(-ph-n*t)))): z=-z; F=frame(z); q=r@F.T; ph=np.arctan2(q[:,1],q[:,0])
    span=t[-1]-t[0]
    amp,w0,_=scan(t,np.exp(1j*ph),n+np.linspace(-40,40,801)*2*np.pi/span/4)
    n=w0; res=np.unwrap(np.angle(np.exp(1j*(ph-n*t)))); c=np.polyfit(t,res,1); n+=c[0]; lam=c[1]
    L=lam+n*t; d=np.angle(np.exp(1j*(ph-L))); a=np.mean(np.linalg.norm(q,axis=1))
    dm=np.linspace(-1,1,2401)*np.radians(1.2)
    # The ellipse by how the distance changes: r = a (1 - e cos(L - w)).
    e,wd,wa=scan(t,(1-np.linalg.norm(q,axis=1)/a)*np.exp(1j*L),dm); e*=2
    i,Od,Oa=scan(t,q[:,2]/a*np.exp(-1j*L),dm); i*=2;
    O=-(Oa+np.pi/2); Od=-Od
    de=np.arcsin(z[2]); al=np.arctan2(z[1],z[0])
    q0=[a,lam,n,wa,max(e,1e-5),wd,max(i,1e-4),O,Od,al,de]
    ex=0; sc=np.array([a,1,1e-5,1,1e-2,1e-4,1e-2,1,1e-4,1e-2,1e-2])
    def run(q0,ex):
        s=np.concatenate([sc]+[[1e-2,1e-5,1]]*ex)
        f=least_squares(lambda x:((model(x,t,ex)-r)/a).ravel()[::3 if len(t)>9000 else 1],q0,x_scale=s,max_nfev=60); return f.x
    q1=run(q0,0)
    for ex in range(1,5):
        g=model(q1,t,ex-1); 
        FF=frame([np.cos(q1[10])*np.cos(q1[9]),np.cos(q1[10])*np.sin(q1[9]),np.sin(q1[10])]); A,B=g@FF.T,r@FF.T
        dl=np.angle(np.exp(1j*(np.arctan2(B[:,1],B[:,0])-np.arctan2(A[:,1],A[:,0]))))
        am,w,phz=scan(t,dl,np.concatenate([np.linspace(.2,60,600)*2*np.pi/span, np.linspace(60*2*np.pi/span,.35,9000)]))
        if 2*am<1.5e-4: break
        q2=run(np.concatenate([q1,[2*am,w,phz+np.pi/2]]),ex)
        q1=q2
    g=model(q1,t,(len(q1)-11)//3); err=np.linalg.norm(g-r,axis=1)/a
    print("// %s: %.3f degrees off, at most %.3f" % (name, np.degrees(np.sqrt(np.mean(err**2))), np.degrees(err.max())))
    sways = ", ".join("(%s, %s, %s)" % (told(q1[n]), told(q1[n + 1]), told(turn(q1[n + 2]))) for n in range(11, len(q1), 3))
    print(f"""Moon {{ name: "{name}", planet: SkyBodyKind::{planet}, radius_km: {radius}, brightness: {brightness}, orbit: Orbit {{
    wide_km: {q1[0]:.1f}, longitude: {told(turn(q1[1]))}, motion: {float(q1[2])!r}, periapsis: {told(turn(q1[3]))}, eccentricity: {told(q1[4])},
    periapsis_moves: {told(q1[5])}, tilt: {told(q1[6])}, node: {told(turn(q1[7]))}, node_moves: {told(q1[8])},
    pole: ({told(turn(q1[9]))}, {told(q1[10])}), sways: &[{sways}],
}} }},""", flush=True)
