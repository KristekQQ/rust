"""Shape the finite backlight cone before the rotating sails cast their shadows."""
from math import cos, sin, tau
from make_sunset import SUN, image_png, write_asset

# A single-sided lighting flag faces the point source. Its opening narrows
# the outdoor spill just as the cathedral wall narrows the light from its window.
# Frame the chimney and the passing western sail in a single pool of light.
# Keeping this aperture close to the lamp leaves both landmarks in penumbra.
cx, cy, cz = SUN[0] + .17, SUN[1] - .29, SUN[2] + .64
positions, indices = [], []
for i in range(96):
    a, b = i*tau/96, (i+1)*tau/96
    def rim(t):
        r=1+.12*sin(3*t+.7)+.08*sin(5*t-.4)
        return cx+.28*r*cos(t), cy+.058*r*sin(t), cz
    def outer(t):
        return cx+3*cos(t), cy+3*sin(t), cz
    start=len(positions)
    positions.extend([rim(a),rim(b),outer(b),outer(a)])
    indices.extend([(start,start+1,start+2),(start,start+2,start+3)])
# Curved silhouettes break the backlight into irregular gaps. Keep the central
# eye-to-sun line in shade so nearby haze cannot bleach the whole foreground.
for offset, width, phase in [(-.105,.042,1.0),(-.023,.036,.4),(.055,.020,-.3),(.126,.032,1.9)]:
    for k in range(20):
        def edge(j, side):
            v = j / 20 - .5
            bend = .019*sin(v*5+phase) + .007*sin(v*16+phase)
            thickness = width*(.78+.19*cos(v*8+phase))
            return (cx+offset+.31*v+bend+side*thickness, cy+v*.55, cz)
        n = len(positions)
        positions.extend([edge(k,-1),edge(k+1,-1),edge(k+1,1),edge(k,1)])
        indices.extend([(n,n+1,n+2),(n,n+2,n+3)])
texture=image_png(1,1,3,lambda *_:(80,60,50))
write_asset("sun-aperture.gltf","Sunlight aperture",[("Back of light aperture",positions,[(0.,0.)]*len(positions),indices,texture,False)])
