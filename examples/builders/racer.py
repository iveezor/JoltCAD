"""R42 / Sunburst. Regenerate the model in the current directory with Python 3.11+."""
import math
from pathlib import Path
from math import cos, sin, pi, radians, sqrt
from collections import Counter

out = ['// R42 / SUNBURST   +Z up, forward -Y, metres']
palette = """
paint FF540B .24 .23
ink 111521 .23 .38
shadow 070C12 .08 .74
carbon 252939 .34 .37
rubber 22222A 0 .62
glass 112339 .64 .109
glint 34536B .38 .18
ivory FFF1D3 .16 .28
brake 6A7180 .57 .37
rim BACAD1 .8 .18
steel E0E8E1 .83 .22
titanium 434751 .7 .23
gold FFAC2D .51 .23
signal E6220B .1 .27
lamp EFFFFF .06 .14
beam A5F5FF .04 .19
amber FFBB23 .1 .2
"""
out.extend("mat "+c for c in palette.strip().splitlines())
count = Counter()
def f(a):
    if isinstance(a,str):
        return a
    return str(round(a,6)) if abs(a)>0.0000005 else '0'
def fmt(*a):return ' '.join(map(f,a))
def vec(x):return ','.join(map(f,x))
def geo(k,t,c,p,args,r=None,shade=None):
    count[k]+=1
    uid=f'{k}.{count[k]}'
    out.append(f'{t} {uid} {args} :{c}'+(f' @{vec(p)}' if p else '')+(f' ^{vec(r)}' if r else ''))
    if shade:
        out.append('shade '+uid+' '+f(shade))
def box(k,c,p,d,b=0,r=None,s=2):
    geo(k,'box',c,p,fmt(*d,b,s),r)
def cyl(k,c,p,rad,w,n=40,r=(0,90,0)):
    geo(k,'cylinder',c,p,fmt(rad,w,n),r)
def arc(k,c,p,rad,t,n=64,r=(0,90,0),m=8):
    geo(k,'torus',c,p,fmt(rad,t,n,m),r)
def pipe(k,c,pts,t,n=8):
    geo(k,'tube',c,None,fmt(t,n,*map(vec,pts)))
def side(k,c,x,d,pts):
    geo(k,'extrude',c,(x,0,0),fmt(d,*map(vec,pts)),(90,0,90))
def plan(k,c,z,d,pts):
    geo(k,'extrude',c,(0,0,z),fmt(d,*map(vec,pts)))
def loft(k,c,rows,angle=42):
    rows=sorted(rows,reverse=True)
    geo(k,'loft',c,None,' '.join(f(-y)+':'+':'.join(map(vec,pts)) for y,pts in rows),(90,0,0),angle)
def band(k,c,points):
    # Rounded cross sections along the vehicle's length
    shape=[(-.88,0),(.88,0),(.98,.06),(1,.22),(1,.75),(.962,.9),(.83,.97),(.61,.992),(0,1),(-.61,.992),(-.83,.97),(-.962,.9),(-1,.75),(-1,.22),(-.98,.06)]
    loft(k,c,[(y,[(x0+x*w,z+(h-z)*a) for x,a in shape]) for y,x0,w,z,h in points],50)
def decal(k,c,x0,w,rows):
    loft(k,c,[(y,[(x0-w*.5,z-.013),(x0+w*.5,z-.013),(x0+w*.5,z+.004),(x0-w*.5,z+.004)]) for y,z in rows],28)

# Layered undertray and nose
hull=[(-2.425,0,.67,.164,.363),(-2.35,0,.725,.14,.397),(-2.0,0,.71,.13,.47),
      (-1.51,0,.69,.13,.525),(-1.1,0,.703,.13,.556),(-.79,0,.765,.13,.589),
      (0,0,.785,.13,.638),(.81,0,.75,.13,.705),(1.4,0,.71,.13,.71),(2.22,0,.73,.16,.704),(2.32,0,.765,.208,.673)]
band('body.tub','paint',hull)
box('body.tray','carbon',(0,0,.111),(1.389,4.56,.098),.028)
band('body.splitter','ink',[(-2.525,0,.63,.059,.111),(-2.47,0,.96,.059,.113),(-2.389,0,1.12,.06,.116),(-1.88,0,1.122,.066,.116),(-1.831,0,.65,.066,.116)])
band('body.valance','shadow',[(-2.437,0,.73,.117,.246),(-2.32,0,1.05,.117,.317),(-1.86,0,1.059,.115,.34)])
for x in [-.34,-.18,0,.18,.34]:
    box('nose.post','carbon',(x,-2.44,.17),(.012,.032,.119),.003)
for i in range(3):
    box('nose.grille','titanium',(0,-2.438,.13+i*.031),(1.24,.008,.005))
for x,w,c in [(-.115,.064,'ink'),(.054,.191,'ivory')]:
    decal('nose.stripe',c,x,w,[(y,h) for y,_,_,_,h in hull[:6]])

# Continuous wheel wells, illuminated nose cheeks and door sills
track=[(-2.4,.745,.265,.382,.157),(-2.36,.765,.295,.456,.15),(-2.19,.77,.317,.564,.13),
       (-1.98,.776,.32,.693,.13),(-1.86,.78,.315,.757,.217),
       (-.982,.776,.309,.76,.201),(-.80,.757,.31,.716,.13),(-.54,.75,.31,.682,.13),
       (.22,.75,.31,.672,.13),(.69,.75,.323,.732,.13),(.918,.759,.333,.8,.21),
       (1.812,.763,.335,.804,.217),(2.154,.777,.308,.766,.17),(2.31,.721,.326,.74,.25)]
for ax,h in [(-1.42,.76),(1.36,.807)]:
    for i in range(25):
        a=i*pi/24
        track.append((ax-.421*cos(a),.777,.318,h+.093*sin(a),.365+.412*sin(a)))
track.sort()
for s in [1,-1]:
    band('body.blister','paint',[(y,s*x,w,b,h) for y,x,w,h,b in track])
    for cy in (-1.42,1.36):
        pts=[(s*1.085,cy-.42*cos(i*pi/28),.374+.413*sin(i*pi/28)) for i in range(29)]
        pipe('arch.trim','carbon',pts,.012)
        pipe('arch.inner','shadow',[(s*.85,y,z+.004) for x,y,z in pts],.04)
    box('sill.white','ivory',(s*.943,-.022,.172),(.28,1.864,.094),.011)
    box('sill.black','ink',(s*.9,-.022,.103),(.427,1.865,.094),.02)
    box('sill.edge','rim',(s*1.1,-.022,.089),(.021,1.816,.018),.008)
    box('sill.panel','paint',(s*.948,-.01,.39),(.241,1.874,.37),.025)
    side('inlet.recess','ink',s*1.076,.04,[(.27,.224),(.518,.566),(.907,.66),(.819,.24)])
    for j in range(5):
        box('inlet.strake','titanium',(s*1.095,.718+.015*j,.268+.065*j),(.027,.17,.012),.003,r=(0,0,8*s))
    side('inlet.blade','paint',s*1.103,.033,[(.72,.19),(.866,.611),(.925,.655),(.87,.187)])
    side('door.slash','ivory',s*1.055,.055,[(-.88,.199),(-.531,.634),(.323,.634),(.063,.199)])
    side('door.flash','ink',s*1.057,.056,[(.107,.199),(.37,.637),(.472,.637),(.18,.199)])
    # Figure 42 on each side, read correctly from either side of the vehicle
    digits=[[(.109,.294),(.0,.103),(.0,.057),(.121,.057),(.121,0),(.184,0),(.184,.057),(.209,.057),(.209,.112),(.184,.112),(.184,.196),(.121,.196),(.121,.112),(.072,.112),(.174,.294)],
            [(0,.05),(.122,.182),(.122,.227),(.067,.227),(.067,.189),(0,.189),(0,.258),(.036,.294),(.155,.294),(.19,.258),(.19,.162),(.087,.061),(.194,.061),(.194,0),(0,0)]]
    for off,pts in zip([-.229,.01],digits):
        side('number.42','ink',s*1.086,.008,[(-.224+s*(x+off)+.19*(z-.147),z+.249) for x,z in pts])
    # Pod headlights and split canards
    box('headlamp.frame','ink',(s*.77,-2.287,.469),(.485,.197,.076),.033,r=(31,0,s*4))
    for j in [-1,1]:
        box('headlamp.strip','lamp',(s*.77,-2.307+.04*j,.509+.024*j),(.396,.032,.023),.011,r=(31,0,s*4))
    box('headlamp.corner','amber',(s*.995,-2.279,.5),(.035,.105,.028),.011,r=(31,0,s*4))
    box('inlet.front','shadow',(s*.804,-2.401,.293),(.373,.049,.125),.023)
    for j in [-1,0,1]:
        box('inlet.front.slat','titanium',(s*.804,-2.43,.293+.029*j),(.324,.012,.009),.003)
    for j in range(2):
        box('nose.fin','ink',(s*1.052,-2.126,.184+.075*j),(.192,.406,.017),.006,(13,0,s*8))
    for j in range(6):
        y=-1.423+j*.056
        z=.76+.093*sqrt(1-((y+1.42)/.421)**2)
        box('fender.vent','ink',(s*.791,y,z+.003),(.287,.036,.023),.009,(-3-j*2,0,0))
    pipe('cockpit.mirror.arm','carbon',[(s*.78,-.728,.659),(s*.921,-.719,.84),(s*1.045,-.761,.851)],.022)
    box('cockpit.mirror','paint',(s*1.04,-.787,.858),(.245,.155,.112),.045,s=4)
    box('cockpit.mirror.face','rim',(s*1.04,-.706,.858),(.194,.011,.076),.005)


# Full-width curved canopy in local cross-sections
canopy=[(-1.079,.619,.61),(-.921,.67,.695),(-.564,.694,.887),(-.264,.69,1.022),(-.079,.689,1.085),(.16,.683,1.106),(.46,.664,1.087),(.69,.615,1.026),(.983,.532,.895),(1.38,.46,.712)]
def glassring(w,h):
    shape=[(-.89,0),(.89,0),(1,.22),(.997,.36),(.885,.79),(.806,.902),(.648,.963),(.41,.989),(0,1),(-.41,.989),(-.648,.963),(-.806,.902),(-.885,.79),(-.997,.36),(-1,.22)]
    return [(w*x,.469+(h-.469)*z) for x,z in shape]
loft('cockpit.tint','glass',[(y,glassring(w,h)) for y,w,h in canopy],55)
band('cockpit.crown','paint',[(y,0,w,.93,h) for y,w,h in [(-.327,.562,1.003),(-.261,.565,1.039),(-.096,.569,1.101),(.151,.574,1.128),(.46,.567,1.116),(.671,.537,1.069),(1.02,.314,.955)]])
band('cockpit.scoop','ink',[(-.106,0,.173,1.075,1.142),(.176,0,.146,.999,1.173),(.54,0,.14,1,1.147),(.9,0,.101,.936,1.041)])
for s in [1,-1]:
    pipe('glass.seal','paint',[(s*x,y,z) for x,y,z in [(.55,-1.011,.581),(.652,-.689,.724),(.62,-.452,.844),(.567,-.268,.97),(.512,-.136,1.043),(.491,.461,1.007),(.515,.661,.959),(.54,.709,.756)]],.025)
    pipe('glass.divider','ink',[(s*.655,.35,.62),(s*.61,.345,.907),(s*.539,.316,1.038)],.021)
    band('engine.haunch','paint',[(y,s*x,w,b,h) for y,x,w,b,h in [(.328,.614,.1,.526,.679),(.71,.563,.13,.55,.959),(.889,.545,.164,.54,.945),(1.688,.532,.195,.61,.78),(2.26,.551,.232,.617,.753)]])
band('engine.deck','shadow',[(1.01,0,.476,.607,.887),(1.42,0,.459,.64,.828),(1.86,0,.411,.636,.753),(2.208,0,.409,.669,.713)])
for k in range(10):
    box('engine.gills','ink',(0,1.104+k*.114,.901-.018*k),(.862,.092,.051),.009,(-11,0,0))
box('tail.panel','ink',(0,2.322,.521),(2.031,.061,.383),.029)
box('tail.led','signal',(0,2.36,.61),(1.973,.032,.061),.014)
box('tail.lip','paint',(0,2.331,.702),(2.072,.131,.08),.025)
box('tail.diffuser','carbon',(0,2.135,.198),(2.14,.562,.081),.038,(13,0,0))
for j in range(-4,5):
    side('tail.fin','ink',j*.24,.027,[(1.882,.076),(2.454,.157),(2.407,.31),(1.911,.222)])
for s in [1,-1]:
    for j in [0,1]:
        cyl('tail.pipe','titanium',(s*(.479+.161*j),2.341,.407),.077,.179,28,(90,0,0))
        cyl('tail.core','shadow',(s*(.479+.161*j),2.373,.407),.061,.133,28,(90,0,0))
    side('wing.riser','carbon',s*.48,.031,[(1.846,.67),(2.22,.698),(2.302,1.071),(2.156,1.071)])
    side('wing.tip','paint',s*1.043,.036,[(1.836,1.088),(1.921,.928),(2.463,.918),(2.493,1.213),(2.287,1.206)])
box('wing.airfoil','ink',(0,2.204,1.051),(2.107,.495,.061),.028,(11,0,0),4)
box('wing.gurney','ivory',(0,2.395,1.153),(2.065,.191,.038),.011,(16,0,0))
# Wheel origin names are also the rolling groups for the cinematic
for axle,y in [('f',-1.42),('r',1.36)]:
    for lr,s in [('l',-1),('r',1)]:
        name='wheel.'+axle+lr+'.'
        def hub(dx=0,rad=0,angle=0):
            return (s*(.899+dx),y+rad*cos(angle),.365+rad*sin(angle))
        # Tire crown and two recessed rain channels
        tread=[(.273,-.174),(.316,-.166),(.35,-.154),(.361,-.14),(.365,-.12),
               (.365,-.073),(.36,-.071),(.36,-.064),(.365,-.062),(.365,.062),
               (.36,.064),(.36,.071),(.365,.073),(.365,.12),(.361,.14),
               (.35,.154),(.316,.166),(.273,.174)]
        geo(name+'tyre','lathe','rubber',hub(),fmt(80,*map(vec,tread)),(0,90,0),35)
        cyl(name+'sidewall','rubber',hub(.16),.296,.026,80)
        cyl(name+'barrel','shadow',hub(.173),.267,.009,80)
        arc(name+'rib','rubber',hub(.171),.289,.005,80,m=6)
        arc(name+'bead','ink',hub(.175),.267,.006,80,m=6)
        arc(name+'outer','steel',hub(.181),.253,.009,80)
        arc(name+'inner','rim',hub(.181),.239,.006,80)
        arc(name+'recess','titanium',hub(.18),.23,.007,80)
        cyl(name+'disc','brake',hub(.176),.185,.008,72)
        cyl(name+'rotor','titanium',hub(.184),.119,.009,44)
        cyl(name+'bore','shadow',hub(.185),.096,.012,44)
        for j in range(24):
            t=j*pi/12
            cyl(name+'port','ink',hub(.18,.164,t),.009,.002,8)
            cyl(name+'stud','titanium',hub(.19,.249,t+.064),.005,.005,8)
        box('caliper.'+axle+lr,'signal',hub(.185,.16,0 if axle=='f' else pi),(.027,.071,.172),.013)
        # Swept, forked machined spokes
        for j in range(7):
            t=j*2*pi/7
            def radial(pts):
                return [(y+r*cos(t)-s*u*sin(t),.365+r*sin(t)+s*u*cos(t)) for r,u in pts]
            side(name+'spoke','titanium',hub(.211)[0],.019,radial([
                (.047,-.02),(.244,-.043),(.245,-.004),(.115,.016),(.225,.079),(.214,.103),(.066,.03)]))
            side(name+'spoke.face','rim',hub(.223)[0],.007,radial([
                (.046,-.012),(.238,-.04),(.241,-.011),(.101,.012),(.221,.083),(.214,.095),(.066,.022)]))
            cyl(name+'bolt','steel',hub(.228,.054,t),.007,.023,8)
        cyl(name+'hub','titanium',hub(.217),.075,.03,44)
        arc(name+'lock','steel',hub(.228),.068,.006,46)
        cyl(name+'center','ink',hub(.225),.044,.024,40)
        cyl(name+'nut','gold',hub(.24),.034,.024,6)
        cyl(name+'plug','rubber',hub(.25),.017,.009,22)
        # Printed sidewall graphics follow the upper and lower arcs
        for a in (pi*.5,pi*1.5):
            for edge in (-1,1):
                pts=[hub(.169,.312,a+edge*(.43+j*.043)) for j in range(16)]
                pipe(name+'line','gold',pts,.0048,5)
            for j in range(7):
                t=a+(j-3)*.097
                box(name+'mark','ivory' if j<5 else 'gold',hub(.169,.312,t),(.009,.038,.014),.002,
                    (math.degrees(t)+16*s,0,0),1)

# Details stay fixed while the wheels roll
for s in [1,-1]:
    for cy in [-1.42,1.36]:
        # inboard wheel tub
        band('arch.tub','paint',[(cy+u,s*.577,.113,.258,h) for u,h in
                                 [(-.502,.648),(-.36,.745),(-.166,.797),(0,.814),(.171,.798),(.362,.735),(.483,.662)]])
        cyl('arch.shadow','shadow',(s*.668,cy,.415),.369,.093,50)
    # nose graphic
    box('nose.naca','shadow',(s*.33,-1.862,.478),(.237,.371,.024),.011,(6,0,-7*s))
    for i in range(6):
        y=-2.023+.062*i
        z=.476+.007*i
        box('nose.gill','carbon',(s*(.311+i*.007),y,z),(.191,.034,.014),.005,(17,0,-8*s))
    for idx in [-1,1]:
        x=s*.418
        y=-1.294+.055*idx
        cyl('nose.latch','steel',(x,y,.535+.004*idx),.019,.01,16,(4,0,0))
    box('nose.strut','ink',(s*.537,-2.386,.144),(.023,.034,.167),.006,(42,0,0))
    box('nose.splitter.trim','ivory',(s*.808,-2.475,.077),(.307,.012,.019),.004)
    # visible lateral seam & side plates
    pipe('door.latch','carbon',[(s*1.071,-.657,.613),(s*1.084,-.79,.375),(s*1.081,-.9,.214)],.006)
    for j in range(3):
        box('door.tag','ivory',(s*1.074,-.838,.481-.046*j),(.012,.121-.016*j,.019),.003)
    for j in range(9):
        cyl('sill.pin','steel',(s*1.116,-.795+j*.188,.096),.005,.008,10)
    for j in range(4):
        box('side.scallop','ink',(1.089*s,1.923+j*.062,.461),(.023,.036,.236),.009,(-21,0,s*5))
    # tail end plates
    side('wing.tip.flash','ivory',s*1.063,.008,[(2.07,.95),(2.218,.95),(2.35,1.18),(2.2,1.165)])
    side('wing.tip.flash','ink',s*1.063,.008,[(2.267,.95),(2.31,.95),(2.436,1.18),(2.394,1.18)])
    for j in range(4):
        cyl('wing.stud','steel',(s*1.068,2.066+.117*j,1.023+.019*j),.008,.012,8)
    for j in range(3):
        box('tail.rib','carbon',(s*.903,2.353,.469-.04*j),(.147,.016,.014),.005)
    # aerodynamic roof fillets
    pipe('glass.header','ink',[(s*x,y,z) for x,y,z in [
        (0,-.352,.99),(.254,-.344,.981),(.454,-.296,.972),(.537,-.232,.966),(.54,-.22,.966)]],.023)
    pipe('body.seal','ink',[(s*x,y,z) for x,y,z in [
        (.395,-.918,.623),(.601,-.707,.651),(.673,-.556,.677),(.683,-.356,.685),(.678,.161,.684),(.628,.491,.697)]],.012)
    # clipped accent on each mirror
    box('mirror.trim','ink',(s*1.044,-.863,.862),(.169,.012,.017),.005)
    box('mirror.signal','amber',(s*1.097,-.868,.862),(.06,.011,.012),.005)
    # gate at front of the rear fender
    side('arrow.plate','ink',s*1.068,.046,[(.746,.647),(.895,.649),(.91,.726),(.782,.715)])
    for i in range(3):
        box('arrow.slash','ivory',(s*1.095,.806+i*.033,.682),(.009,.015,.041),0,(-26,0,0))
    side('arch.skirt','ink',s*1.056,.058,[(1.794,.125),(1.771,.277),(2.175,.267),(2.129,.159)])
    box('sill.end','paint',(s*.985,-1.877,.208),(.19,.09,.176),.01)
    # ring of countersunk fasteners near wheel arch
    for cy in [-1.42,1.36]:
        for i in range(10):
            t=.184+i*.301
            cyl('arch.fastener','steel',(s*1.086,cy-.432*cos(t),.372+.441*sin(t)),.0055,.029,8)
# Fuel cap, race electronics, and canopy controls
for i in range(7):
    a=i*2*pi/7
    cyl('fuel.stud','rim',(.822+.093*cos(a),1.364+.093*sin(a),.918),.007,.012,8,(0,0,0))
cyl('fuel.surround','ink',(.822,1.364,.893),.118,.036,56,(0,0,0))
arc('fuel.bead','steel',(.822,1.364,.909),.108,.007,56,(0,0,0))
cyl('fuel.recess','brake',(.822,1.364,.913),.078,.016,48,(0,0,0))
cyl('fuel.cap','titanium',(.822,1.364,.917),.068,.021,48,(0,0,0))
box('fuel.open','gold',(.822,1.364,.933),(.082,.015,.019),.006)
cyl('wiper.socket','ink',(.336,-1.049,.603),.023,.054,18,(0,0,0))
box('cockpit.scoop.inlet','shadow',(0,-.108,1.113),(.274,.014,.043),.006)
# Wiper
pipe('glass.wiper.pivot','ink',[(.336,-1.054,.624),(.309,-.903,.715),(.159,-.695,.833),(.072,-.599,.895)],.009)
pipe('glass.wiper.blade','ink',[(.303,-.95,.686),(.23,-.809,.762),(.124,-.659,.85),(.057,-.538,.909),(-.081,-.36,.987)],.014)
box('tail.light','signal',(0,2.362,.463),(.261,.033,.074),.009)
for j in range(8):
    box('tail.indicator','amber',(-.102+.029*j,2.382,.463),(.016,.014,.041),.005)
with Path('racer.forge').open('x', encoding='utf-8') as target:
    target.write('\n'.join(out)+'\n')
