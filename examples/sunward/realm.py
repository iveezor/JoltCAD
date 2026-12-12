"""Seaward precincts. Regenerate with python3 realm.py (standard library)."""
from math import cos, sin, radians, pi, tan, hypot
from pathlib import Path
from random import Random

rng = Random(1891)
lines = ['// Seaward precincts. +Z up, south at -Y, metres.']
palette = dict(
    stone='E8C89D', arch='FFEDCA', limestone='F6DEB6', shadow='976852', ash='B39278',
    base='997967', sandstone='C79878', pavement='E7CBA3', brick='B35438', tile='D76D43',
    vermilion='B62E20', cloth='EC4630', jade='16636A', patina='318688', slate='103E4C',
    glass='22343C', glass2='4B4E4C', glow='FFBE58', brass='DB9037 .53 .3',
    gold='FFC04B .45 .26', wood='724030', wood2='AE6740', canvas='FFF1CE', sand='E8B375',
    terra='D08257', cream='FFE4BC', blush='F3B17F', pine='185E50', leaf='588252',
    pear='8E9F48', evergreen='1F4D41', bronze='774524 .44 .4', sky='8AB3A8')
lines.extend(f'mat r.{key} {value}' for key,value in palette.items())
assets = {}
counts = {}

def fmt(n):
    return str(round(n,4)).removesuffix('.0')

def vec(*p):
    return ','.join(map(fmt,p))

def at(x,y,z,a=0):
    global X,Y,Z,A
    X,Y,Z,A = x,y,z,a

def loc(x,y):
    c,s = cos(radians(A)),sin(radians(A))
    return X+x*c-y*s,Y+x*s+y*c

def shape(style,mat,x,y,z,args,rz=0,rx=0,ry=0):
    key=f'{group}.{mat}'
    i=counts[key]=counts.get(key,0)+1
    name=f'r.{key}.{i}'
    k=(style,mat,args)
    # Reference the first instance of repeated meshes to share their vertex buffers.
    if k in assets:
        cmd=f'copy {assets[k]} {name}'
        suffix=''
    else:
        assets[k]=name
        cmd=f'{style} {name} {args}'
        suffix=f' :r.{mat}'
    lines.append(cmd+' @'+vec(*loc(x,y),Z+z)+' ^'+vec(rx,ry,A+rz)+suffix)

def box(m,x,y,z,w,d,h,angle=0,b=0):
    shape('box',m,x,y,z,' '.join(map(fmt,(w,d,h)))+(' '+fmt(b)+' 1' if b else ''),angle)

def cyl(m,x,y,z,r,h,n=16,rx=0):
    shape('cylinder',m,x,y,z,f'{fmt(r)} {fmt(h)} {n}',rx=rx)

def cone(m,x,y,z,r,s,h,n=12):
    shape('cone',m,x,y,z,f'{fmt(r)} {fmt(s)} {fmt(h)} {n}')

def turned(m,x,y,z,n,*profile):
    shape('lathe',m,x,y,z,str(n)+' '+' '.join(vec(*pair) for pair in profile))

def ball(m,x,y,z,r):
    shape('sphere',m,x,y,z,f'{fmt(r)} 12 8')

def prof(m,x,y,z,d,pts,a=0):
    shape('extrude',m,x,y,z,fmt(d)+' '+' '.join(vec(*p) for p in pts),a,90)

def ring(m,x,y,z,r,t):
    shape('torus',m,x,y,z,f'{fmt(r)} {fmt(t)} 32 6',rx=90)

def arc(r,h,b=0):
    return [(r*u,b+h*v) for u,v in [(-1,0),(-.96,.24),(-.83,.46),(-.62,.67),(-.34,.85),(0,1),(.34,.85),(.62,.67),(.83,.46),(.96,.24),(1,0)]]

def light(m,x,y,z,w,h,a=0):
    prof(m,x,y,z,.12,[(-w/2,0)]+arc(w/2,h*.32,h*.68)+[(w/2,0)],a)

def merlons(m,x,y,z,w,d,h,n):
    pts=[(-w/2,0),(-w/2,h)]
    for i in range(n):
        a=w*((i+.245)/n-.5)
        b=w*((i+.755)/n-.5)
        pts.extend([(a,h),(a,h*.48),(b,h*.48),(b,h)])
    prof(m,x,y,z,d,pts+[(w/2,h),(w/2,0)])

def pennant(x,y,z,k):
    cyl('brass',x,y,z+1.35*k,.058*k,3.05*k,8)
    ball('gold',x,y,z+2.88*k,.13*k)
    prof('cloth',x,y,z,.055,[(k*a,k*b) for a,b in [(0,2.66),(1.7,2.45),(2.9,2.56),(4.5,2.18),(3.3,2.15),(4.3,1.7),(2.7,1.88),(1.6,1.61),(0,1.73)]])

def spire(x,y,z,r,h):
    turned('jade',x,y,z,16,(r,0),(.89*r,h*.05),(.72*r,h*.13),(.46*r,.35*h),(.17*r,.78*h),(.06*r,h))
    for q,b in [(.15,.72),(.36,.467),(.77,.184)]:
        cone('patina',x,y,z+h*q,r*b*1.054,r*b*.9,h*.045,16)
    cyl('gold',x,y,z+.04,r*1.022,.16,16)
    ball('gold',x,y,z+h,r*.094)
    cone('brass',x,y,z+h+.5,r*.046,0,1.3)

def watch(x,y,z,r,h,roof,slits):
    turned('stone',x,y,z,24,(r*1.15,0),(r*1.15,1),(r,2.1),(r,h-2.1),(1.12*r,h-1.2),(1.12*r,h))
    for m,d,b,t in [('base',.23,1.18,.59),('limestone',2,1.07,.36),('limestone',h-2,1.055,.36),('arch',h-.38,1.17,.48)]:
        cyl(m,x,y,z+d,b*r,t,24)
    for i in range(slits):
        a=i*360/slits
        sx,sy=sin(radians(a)),cos(radians(a))
        light('glow' if i%3==1 else 'glass',x+sx*r*.99,y-sy*r*.99,z+h-5.7,.55,2.85,a)
    if roof:
        spire(x,y,z+h,1.28*r,roof)
    else:
        for i in range(9):
            a=i*40
            box('limestone',x+r*sin(radians(a)),y-r*cos(radians(a)),z+h+.43,r*.47,.59,1.04,a)

def report():
    print(group,sum(counts.values()))

group='rampart'
r=42.0
for i in range(1,16):
    a=i*22.5
    at(r*sin(radians(a)),-r*cos(radians(a)),42,a)
    w=r*2*tan(pi/16)
    box('stone',0,0,3.75,w+.35,3.36,7.8)
    for m,y,z,d,h in [('base',0,.53,4,1.1),('limestone',0,1.17,3.87,.35),('ash',0,7,3.82,.53),('arch',0,7.59,4.1,.66)]:
        box(m,0,y,z,w+.44,d,h)
    merlons('limestone',0,-1.38,7.91,w,.94,1.8,9)
    box('ash',0,1.57,8.32,w,.63,.8)
    for j in range(-3,4):
        box('stone',j*1.76,-1.77,6.55,.5,.45,1.06,b=.075)
    for j in (-1,0,1):
        light('glass',j*3.4,-1.68,3.58,.52,1.79)
    if i%2:
        for sign in [-1,1]:
            prof('vermilion',sign*3,-2.12,2.12,.1,[(-.86,5),(.86,5),(.86,1.1),(0,0),(-.86,1.1)])
            cyl('gold',sign*3,-2.22,5.4,.51,.1,10,90)
for i in range(1,15):
    a=11.25+i*22.5
    x,y=r*1.02*sin(radians(a)),-r*1.02*cos(radians(a))
    at(x,y,42,a)
    peak=i in [1,3,6,8,11,14]
    watch(0,0,0,3.18 if peak else 2.63,14.05 if peak else 11.33,8.9 if peak else 0,8)
    if peak:
        A=0
        pennant(0,0,23,1.1)
report()

group='sunport'
at(0,-42,42)
for sign in [-1,1]:
    x=sign*8.9
    watch(x,0,-.3,3.89,19,12.1,12)
    pennant(x,0,30.7,1.27)
    cyl('ash',x,0,9.1,4.05,.57,32)
    cyl('limestone',x,0,9.45,4.28,.38,32)
    for i in range(16):
        a=22.5*i
        box('limestone',x+4.28*sin(radians(a)),-4.28*cos(radians(a)),17.14,.63,.62,1.37,a,b=.1)
    for i in [-1,0,1]:
        a=i*39
        light('glass',x+3.87*sin(radians(a)),-3.87*cos(radians(a)),3.8,.62,3.18,a)
    prof('vermilion',x,-4.19,4,.14,[(-1.1,10),(1.1,10),(1.1,0),(0,1),(-1.1,0)])
    cyl('gold',x,-4.33,11.2,.64,.13,16,90)
    for s in [-1,1]:
        box('gold',x+s*.94,-4.29,9.18,.073,.08,9.51)
# Open pointed gate and a stepped surround, with nested arch mouldings.
prof('stone',0,0,0,5.5,[(-8,0),(-8,14),(8,14),(8,0),(4.7,0)]+arc(4.7,5,5)[::-1]+[(-4.7,0)])
for i,m in enumerate(['ash','arch','sandstone','limestone']):
    b=4.68+i*.36
    prof(m,0,-2.82,0,1.0-i*.13,[(-b,0)]+arc(b,b+.28,5)+[(b,0),(b+.39,0)]+arc(b+.39,b+.67,5)[::-1]+[(-b-.39,0)])
for s in [-1,1]:
    box('arch',s*5.48,-3.03,5,1.94,1.1,.52,b=.08)
    box('base',s*5.53,-3,1,1.8,1,2)
box('arch',0,0,13.86,15,6.1,.71,b=.09)
merlons('limestone',0,-2.36,14.09,15,1,1.81,10)
cyl('slate',0,-3.29,12.43,2.04,.36,32,90)
ring('gold',0,-3.6,12.43,1.89,.14)
prof('gold',0,-3.66,12.43,.16,[(sin(i*pi/12)*(1.73 if i%2==0 else 1.),cos(i*pi/12)*(1.73 if i%2==0 else 1.)) for i in range(24)])
cyl('glow',0,-3.8,12.43,.736,.2,24,90)
report()

group='viaduct'
at(0,-103.5,0)
box('ash',0,0,40.82,10.15,127,1.64)
box('arch',0,0,41.57,10.75,127,.51)
box('pavement',0,0,41.92,10.4,127,.24)
for sign in (-1,1):
    box('shadow',3.63*sign,0,42.056,.29,127,.042)
    box('brass',3.32*sign,0,42.052,.075,127,.04)
    prof('limestone',sign*4.86,0,42,.7,[(-63.5,0),(-63.5,1.09),(63.5,1.09),(63.5,0)],90)
    box('ash',sign*4.86,0,43.09,.87,127,.18)
# Limestone pavers with a bronze centreline compass at each bay.
for lane in [-1,0,1]:
    for j in range(50):
        z=42.039
        y=-62.4+2.51*j+(.73 if lane!=0 else 0)
        box('limestone' if (j+lane)%3 else 'pavement',2.13*lane,y,z,2.103,2.48,.062,b=.019)
for i in range(6):
    at(0,-56-i*20,0,90)
    cyl('slate',0,0,42.077,1.9,.026,32)
    cyl('brass',0,0,42.095,1.81,.021,32)
    cyl('pavement',0,0,42.108,1.65,.017,32)
    for k in range(2):
        box('brass',0,0,42.119+k*.002,1.78,1.78,.014,45*k)
    cyl('slate',0,0,42.134,.74,.015,16)
    cyl('gold',0,0,42.149,.58,.019,16)
    prof('stone',0,0,0,8.22,[(-10,19)]+arc(8,14.3,19)+[(10,19),(10,40.38),(-10,40.38)])
    prof("limestone",0,0,0,9.15,arc(7.91,14.25,19)+arc(9.4,16,19)[::-1])
    for a in [-1,1]:
        for j in range(-3,4):
            x=j*2.35
            h=2.36+5.19*(abs(j)/3)**1.65
            y=4.14*a
            prof('ash',x,y,39.4-h,.18,[(-.83,0),(-.83,h-.72),(0,h),(.83,h-.72),(.83,0)])
            prof('shadow',x,y+.08*a,39.56-h,.13,[(-.6,0),(-.6,h-1.2),(0,h-.58),(.6,h-1.2),(.6,0)])
        for j in range(-2,3):
            box('limestone',j*3.35,a*4.87,42.75,.68,1,1.58,b=.1)
        box('brass',0,a*4.53,35.07,1.13,.4,2.29,b=.1)
        box('arch',0,a*4.72,35.9,1.48,.36,.42)
for i in range(7):
    at(0,-46-i*20,0)
    box('base',0,0,1.72,13.62,6.84,6.1,b=.52)
    box('ash',0,0,12,10.32,4.11,18,b=.2)
    box('limestone',0,0,19.12,11.1,4.8,1.16,b=.21)
    box('limestone',0,0,5,11.91,5.65,.91,b=.12)
    for side in [-1,1]:
        x=4.84*side
        turned('sandstone',x,0,-.5,8,(3.4,0),(3.4,4),(2.7,7),(2.22,18),(2.21,20),(1.74,21),(1.53,37),(1.27,40))
        for h,r2 in [(4,3.32),(18.35,2.51),(38.2,1.77),(40.2,1.74)]:
            cyl('limestone',x,0,h,r2,.54,8)
        cyl('stone',x,0,41.09,1.45,2.7,8)
        # A lantern urn or a slender processional standard at each pier.
        turned('slate',x,0,42,8,(.91,0),(.91,.37),(.63,.48),(.6,1.48),(.84,1.63),(.83,1.86),(.29,2.01),(.18,3.42),(.54,3.58),(.62,3.93))
        cyl('glow',x,0,46.41,.47,1.08,8)
        for j in range(4):
            cyl('brass',x+.47*cos(j*pi/2),.47*sin(j*pi/2),46.41,.064,1.16,6)
        cyl('gold',x,0,45.95,.59,.13,8)
        cyl('slate',x,0,46.94,.62,.17,8)
        cone('gold',x,0,47.39,.69,.09,.93,8)
        if i%2==1:
            pennant(x,0,47.79,1.2)
report()

def cypress(x,y,z,k):
    cyl('wood',x,y,z+k,.14*k,k*2.2,7)
    turned(rng.choice(['pine','evergreen','pine','leaf']),x,y,z,8,
        (.15*k,1*k),(.78*k,1.5*k),(1.01*k,3*k),(.85*k,5.2*k),(.43*k,7*k),(0,8.25*k))

def house(w,d,n,roof,mat):
    h=3.1*n+.37
    pitch=rng.choice([.36,.46,.56])
    rise=w*pitch
    # Projecting triangular gables, overhanging tile slabs and a ridged clay coping.
    prof(mat,0,0,-.16,d,[(-w/2,0),(-w/2,h),(0,h+rise),(w/2,h),(w/2,0)])
    prof(roof,0,0,h-.22,d+.78,[(x*w,y*rise) for x,y in
        ((-.57,0),(0,1.122),(.57,0),(.57,.115),(0,1.24),(-.57,.115))])
    box('shadow',0,0,.36,w+.28,d+.27,.81)
    box('limestone',0,0,h-3.31,w+.22,d+.25,.28)
    box('wood',0,0,h-.32,w+.6,d+.62,.21)
    box('tile' if roof=='brick' else 'sandstone',0,0,h+rise*1.2-.21,.31,d+.94,.3,b=.05)
    box('shadow',w*.27,.17*d,h+.24*rise,.84,.9,rise*1.99)
    box('cream',w*.27,.17*d,h+rise*1.21,1.1,1.09,.28)
    y=-d/2
    light('wood',0,y,.1,1.4,2.67)
    light('glass',0,y,h-.12,.82,1.27)
    box('cream',0,y-.19,h-.12,1.22,.33,.21)
    for side in (-1,1):
        box('limestone',side*(w*.5-.18),y,h/2,.31,.2,h-.22)
        box('wood',side*w*.29,y-.09,4.13,1.46,.33,.14)
        box('wood2',side*w*.29,y-.081,4.93,.064,.053,1.44)
    for j in range(n):
        for side in [-1,1]:
            light(rng.choice(['glass','glass','glow','glass2']),side*w*.29,y,1.1+j*3.1,.95,1.66)
            light('glass',side*w*.5,0,1.1+j*3.1,.95,1.66,90)
            light('glass2',side*w*.23,-y,1.1+j*3.1,1.01,1.67)
    if rng.random()<.47:
        box('wood',0,y-.5,3.06,w*.87,1.28,.21)
        box('wood2',0,y-1,3.89,w*.87,.15,.21)
        for i in range(7):
            box('wood',w*(i-3)*.135,y-1,3.42,.109,.13,.94)
    else:
        canvas=rng.choice(['jade','vermilion','terra'])
        for i in range(5):
            shape('box',canvas if i%2==0 else 'cream',(i-2)*.63,y-.58,2.77,'.635 1.63 .13',rx=19)

def basilica(green):
    mat='jade' if green else 'brick'
    prof('limestone',0,0,0,12,[(-6,0),(-6,11),(0,15),(6,11),(6,0)])
    prof(mat,0,0,10.92,13,[(-6.5,0),(0,4.39),(6.5,0),(6.5,.62),(0,5.1),(-6.5,.62)])
    ring('brass',0,-6.29,10.9,1.75,.28)
    cyl('slate',0,-6.19,10.9,1.75,.15,20,90)
    for i in range(8):
        a=i*pi/4
        cyl('glow',1.04*cos(a),-6.31,10.9+1.04*sin(a),.33,.13,8,90)
    for s in [-1,1]:
        box('arch',s*2,-6.23,2.65,.56,.71,5.3)
        for i in range(3):
            box('arch',s*6,i*4.5-4.5,5.69,.84,.78,11.42)
            cone('gold',s*6,i*4.5-4.5,12.2,.46,0,2.2)
            if i<2:light('glass',s*6,i*4.5-2.22,4.2,1.97,5.65,90)
        light('glass',s*3.8,-6.02,4.2,1.41,6.14)
    box('arch',0,0,3.4,12.76,12.6,.45)
    light('wood',0,-6.26,.1,3.52,7)
    prof('arch',0,-6.24,0,.52,arc(1.8,2.3,4.57)+arc(2.36,2.98,4.57)[::-1])
    cyl('stone',0,1,15,5.38,8,16)
    for i in range(16):
        a=i*pi/8
        light('glow' if i%2 else 'glass',5.31*sin(a),1-5.31*cos(a),15,.82,3.12,i*22.5)
    cyl('arch',0,1,19,5.72,.54,16)
    if green:
        turned(mat,0,1,19.21,24,(5.68,0),(5.47,1.77),(4.9,3.31),(3.3,5.24),(1.6,6.38),(.84,6.75))
        cyl('limestone',0,1,26.5,.84,2.15,12)
        cone('gold',0,1,28.82,1.14,0,3.26)
        for i in range(12):
            a=i*pi/6
            coords=[(r*sin(a),1-r*cos(a),z+19.26) for r,z in [(5.7,0),(5.48,1.77),(4.91,3.31),(3.31,5.24),(1.61,6.38),(.84,6.75)]]
            shape('tube','brass',0,0,0,'.073 6 '+' '.join(vec(*v) for v in coords))
    else:
        spire(0,1,19.25,5.92,13.38)
    for s in (-1,1):
        x=s*5.85
        box('stone',x,-4.59,10.21,3.11,3.12,20.42)
        for h in [9.2,15,19.7]:
            box('arch',x,-4.59,h,3.59,3.6,.47)
        for a in range(4):
            light('glass',x+1.55*sin(a*pi/2),-4.59-1.55*cos(a*pi/2),15.9,1.68,3.18,a*90)
        spire(x,-4.59,20.42,2.51,8.94 if green else 11.42)

def sailboat(x,y,a,k):
    at(x,y,-.5,a)
    shape('loft','wood',0,0,0,' '.join(fmt(z*k)+':'+':'.join(vec(dx*t*k,dy*t*k) for dx,dy in
           [(-6.4,0),(-2,-1.5),(4.5,-1.27),(5.2,0),(4.5,1.27),(-2,1.5)]) for t,z in [(.74,0),(1,1.97)]))
    box('wood2',0,0,1.99*k,6.66*k,2.31*k,.16*k)
    cyl('wood',0,0,6.23*k,.113*k,10.4*k,9)
    prof('canvas',0,0,0,.094,[(-5.44*k,2.4*k),(-.3*k,10.4*k),(-.16*k,3.2*k)])
    prof('cream',0,0,0,.129,[(.21*k,3.72*k),(.14*k,10.9*k),(3.43*k,9.6*k),(4.87*k,2.94*k)])
    prof('vermilion',0,0,0,.141,[(.25*k,4.36*k),(.25*k,5.1*k),(4.49*k,4.45*k),(4.67*k,3.71*k)])
    for side in (-1,1):
        cyl('brick',1.96*k,side*.075,7.1*k,1.06*k,.07,12,90)
    box('wood',1.87*k,0,3*k,4.51*k,.17*k,.17*k)
    box('sand',0,0,2.07*k,1.86*k,2.33*k,.21*k)
    pennant(0,0,11.18*k,.57*k)

def quay(x,y,z):
    at(x,y,0)
    box('stone',0,-29,z-.56,16.52,7,1.28)
    box('base',0,-31.38,z/2,16.63,2.5,z)
    box('limestone',0,-31.89,z-.14,16.98,1.91,.62)
    h=z-.78
    n=round(h/.255)
    for side in (-1,1):
        for j in range(n):
            hz=.92+h/n*(j+1)
            box('limestone',5.3*side,-32.45-.36*(n-j),hz/2,4,.36,hz)
    end=-36-.36*n
    box('wood2',0,end+1,.85,21,7,.63)
    for i in range(-3,4):
        for t in [-1,1]:
            cyl('wood',i*3.3,end+t*3.37+1,.62,.29,2.93,10)
    for s in [-1,1]:
        box('wood2',s*8.65,end-8,.87,3.32,12,.53)
        for i in range(4):
            cyl('wood',s*10,end-4-3.18*i,.53,.33,3.08,10)
        for i in range(4):
            box('wood' if i==1 else 'wood2',s*(2.75+i*.96),end+.88,1.69,.89,.84,1.1,6*i,b=.046)
    sailboat(x-3,y+end-9,75,.93)
    sailboat(x+16,y+end-9,45,.7)

for group,cx,cy,base,extent,green in [('vespers',-75,-52,8,32,True),('eastbank',74,-24,13,31,False)]:
    at(cx,cy,base)
    cyl('ash',0,0,-.66,extent+.5,1.62,40)
    cyl('stone',0,0,.07,extent+.81,.48,40)
    cyl('base',0,0,-1.97,extent+.55,1.23,40)
    cyl('pavement',0,0,.33,extent-.32,.31,40)
    at(cx,cy+2,base+.45,0 if green else 8)
    basilica(green)
    for idx,rad in enumerate([15.92,24.84]):
        slots=11 if idx==0 else 17
        for i in range(1,slots):
            a=360*i/slots+(1 if green else -3)
            ax=cx+rad*sin(radians(a))
            ay=cy-rad*cos(radians(a))
            at(ax,ay,base+.49,a+rng.uniform(-4,4))
            if (idx==1 and i in [4,12,15]) or (idx==0 and i in [2,9]):
                cypress(-1.5,0,0,1.39)
                cypress(.61,1,0,1.8)
                cypress(2.41,1,0,1.23)
            else:
                n=rng.choice([2,2,3,3,4]) if idx==0 else rng.choice([2,2,2,3])
                roof=rng.choice(['tile','brick','brick','jade','patina'] if green else ['tile','brick','vermilion','tile'])
                house(rng.choice([6,7,7.52]),rng.choice([5.25,6.03,7.18]),n,roof,rng.choice(['stone','sand','blush','cream','terra','sky']))
    # Quay awnings, belvedere rail and twin mooring beacons.
    at(cx,cy,base+.48)
    for sign in (-1,1):
        x=sign*8.6
        cypress(sign*4.71,-9.89,0,.94)
        cypress(sign*6.82,-11.14,0,1.14)
        turned('ash',x,-29.15,0,12,(.96,0),(.84,1.32),(.49,1.55),(.39,3.89),(.83,4.18),(.81,4.45))
        cyl('glow',x,-29.15,5.16,.58,1.46)
        cone('jade',x,-29.15,6.55,1.01,0,1.86)
        box('wood',sign*3.46,-18,1.98,2.38,3.21,.17)
        box('wood2',sign*3.46,-18,.63,2.02,2.65,1.22)
        for j in (-1,1):
            for k in (-1,1):
                cyl('wood',sign*3.46+1.04*j,-18+k*1.46,1.45,.11,2.95,8)
        for i in range(-3,4):
            prof('canvas' if i%2 else 'cloth',sign*3.46,-18+i*.53,2.94,.525,[(-1.47,0),(0,.86),(1.47,0),(1.47,.14),(0,1.04),(-1.47,.14)])
    for j in range(2,31):
        a=11.25*j
        at(cx+extent*sin(radians(a)),cy-extent*cos(radians(a)),base+.37,a)
        box('ash',0,0,.55,6.37,.42,.66)
        box('limestone',0,0,.97,6.35,.53,.23)
        box('stone',3.09,.24,.75,.66,.7,1.51)
    quay(cx,cy,base+.49)
    report()

group='regatta'
for x,y,a,k in [(-110,-117,37,1.25),(96,-110,-33,1.32),(79,-115,-41,.82),(-50,-128,29,.68),(35,-65,36,1.06)]:
    sailboat(x,y,a,k)
report()
assert sum(counts.values())<=3980
Path(__file__).with_suffix('.forge').write_text('\n'.join(lines)+'\n')
