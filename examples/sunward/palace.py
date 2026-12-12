"""The Heliarch's Palace. Generate the southern nave, cloisters and orrery.

Run with Python 3 from any directory. The output is plain scene source, in
metres, with an independent namespace for the palace and shared mesh copies.
"""
from pathlib import Path
from math import sin, cos, radians, pi, hypot, atan2, degrees

palette = {
    'stone':'E8CA99 .02 .73', 'ivory':'FFE7BB .01 .64',
    'chalk':'FFF0D2 .01 .54', 'ochre':'CCA274 .02 .79',
    'sand':'DDB782 .02 .71', 'taupe':'9C7757 .03 .83',
    'foundation':'988278 .02 .81', 'slate':'324451 .18 .56',
    'roof':'175869 .21 .42', 'verdigris':'2F8281 .2 .42',
    'copper':'3F9990 .23 .43', 'shadow':'133C49 .2 .61',
    'gold':'FFB734 .68 .28', 'bronze':'B26C26 .61 .43',
    'bright':'FFD776 .55 .29', 'glow':'FFC55A .05 .24',
    'glass':'132F41 .37 .17', 'sky':'286481 .36 .21',
    'wood':'542622 .05 .63', 'red':'D7341E .03 .53',
    'claret':'92192B .03 .67', 'green':'204F43 .02 .84'
}
lines=['// Heliarch palace / z = 42 m terrace / southern portal faces -Y']
lines += ['mat p.'+k+' '+v for k,v in palette.items()]
parts=0
source={}
group=''
def section(name):
    global group
    group=name
    lines.append('// '+name)
    print(name,parts)
def fmt(x):
    return str(round(x,4)).removesuffix('.0')
def csv(pt):
    return ','.join(map(fmt,pt))
def put(kind,op,args,pt,mat,rot=(0,0,0)):
    global parts
    parts+=1
    label=f'p.{group}.{kind}{parts}'
    key=(op,args)
    if key in source:
        base='copy '+source[key]+' '+label
    else:
        source[key]=label
        base=op+' '+label+' '+args
    lines.append(base+' @'+csv(pt)+' ^'+csv(rot)+' :p.'+mat)
def box(x,y,z,w,d,h,m,az=0,bevel=0):
    args=' '.join(fmt(v) for v in (w,d,h))
    if bevel: args+=' '+fmt(bevel)+' 1'
    put('block','box',args,(x,y,z),m,(0,0,az))
def turn(x,y,z,r,h,m,n=16,az=0):
    put('drum','cylinder',f'{fmt(r)} {fmt(h)} {n}',(x,y,z),m,(0,0,az))
def ball(x,y,z,r,m):
    put('orb','sphere',fmt(r)+' 12 6',(x,y,z),m)
def profile(x,y,z,p,m,n=16,az=0):
    put('lathe','lathe',str(n)+' '+' '.join(csv(pt) for pt in p),(x,y,z),m,(0,0,az))
def face(x,y,z,p,d,m,a=0):
    put('relief','extrude',fmt(d)+' '+' '.join(csv(pt) for pt in p),(x,y,z),m,(90,0,a))
def rod(pts,r,m,n=6):
    put('rod','tube',fmt(r)+' '+str(n)+' '+' '.join(csv(pt) for pt in pts),(0,0,0),m)
def rim(x,y,z,r,s,m,rx=90,ry=0,az=0):
    put('ring','torus',f'{fmt(r)} {fmt(s)} 36 6',(x,y,z),m,(rx,ry,az))
def at(x,y,r,a,u=0):
    t=radians(a)
    return x+sin(t)*r+cos(t)*u,y-cos(t)*r+sin(t)*u
def pointed(x,y,z,w,h,d,m,a):
    r=w/2
    face(x,y,z,[(-r,0),(r,0),(r,h-w*.73),(.87*r,h-w*.45),(.54*r,h-w*.2),(0,h),(-.54*r,h-w*.2),(-.87*r,h-w*.45),(-r,h-w*.73)],d,m,a)
def lancet(x,y,z,w,h,a=0,light=False,style=1):
    # A deeply molded pointed arch catching a strip of direct light.
    pointed(x,y,z,w*1.25,h+w*.22,.35*w,'ivory',a)
    pointed(*at(x,y,.147*w,a),z+.1*w,w,h,.115*w,'bronze' if style==2 else 'taupe',a)
    pointed(*at(x,y,.19*w,a),z+.14*w,w*.81,h-w*.13,.067*w,'glow' if light else 'glass',a)
    if style:
        box(*at(x,y,.06*w,a),z,w*1.46,.54*w,.19*w,'chalk',a)
        box(*at(x,y,.228*w,a),z+h*.48,.083*w,.078*w,h*.79,'gold' if light else 'ochre',a)
    if style==2 or (style and h>7.6):
        box(*at(x,y,.226*w,a),z+h*.61,.88*w,.076*w,w*.074,'gold',a)
        rim(*at(x,y,.246*w,a),z+h-.62*w,.239*w,.048*w,'gold',90,0,a)
def flag(x,y,z,length,width,a):
    # Folded pennant with alternating facets.
    v=[(0,0),(.25,-.12),(.50,-.05),(.75,.056),(1,0)]
    for i in range(4):
        u,d=v[i]
        u1,d1=v[i+1]
        X,Y=at(x,y,d*length,a,u*length)
        yaw=a-degrees(atan2(d1-d,u1-u))
        span=hypot(d1-d,u1-u)*length
        face(X,Y,z,[(0,-width*(1-u)),(span+.012,-width*(1-u1))]+([] if i==3 else [(span+.012,0)])+[(0,0)],.046,'red' if i%2==0 else 'claret',yaw)
def banner(x,y,z,w,h,a=0):
    face(x,y,z,[(-w/2,0),(w/2,0),(w/2,-h+.4*w),(0,-h),(-w/2,-h+.4*w)],.09,'red',a)
    box(x,y,z+.06,w*1.34,.24,.21,'gold',a)
    sun(*at(x,y,.07,a),z-.44*h,w*.40,a)
def sun(x,y,z,r,a=0):
    points=[]
    for i in range(16):
        angle=pi*i/8
        rad=r*(1. if not i%4 else .71 if not i%2 else .32)
        points.append((sin(angle)*rad,cos(angle)*rad))
    face(x,y,z,points,.085,'bright',a)

def spire(x,y,z,r,h,material='roof',blades=0,streamer=False):
    # Profile with bell-cast eaves, flared edges and a gilded ridge cap.
    def lat(rows,mat):
        profile(x,y,z,[(u*r,v*h) for u,v in rows],mat,16,11.25)
    lat([(1,-.005),(1.095,.015),(1.09,.032)],'shadow')
    lat([(1.095,.016),(1.113,.024),(1.097,.035)],'gold')
    lat([(1.085,.034),(.92,.07),(.78,.16),(.64,.295),(.535,.40),(.546,.414),(.38,.575),(.28,.699),(.12,.88),(.045,.96)],material)
    lat([(.544,.395),(.566,.412),(.531,.429)],'verdigris' if material=='roof' else 'gold')
    lat([(.22,.752),(.234,.767),(.213,.783)],'gold')
    if blades:
        for salt in (.212,.302,.504,.647):
            u=(.78-(salt-.16)*1.04) if salt<.42 else (.546-(salt-.414)*1.01) if salt<.575 else (.38-(salt-.575)*.81)
            lat([(u+.023,salt-.004),(u+.023,salt),(u+.013,salt+.005)],'copper' if material=='verdigris' else 'verdigris')
    for i in range(blades):
        a=i*360/blades
        pts=[(*at(x,y,r*u,a),z+h*v) for u,v in [(1.088,.036),(.921,.071),(.788,.162),(.64,.298),(.551,.415),(.378,.58),(.125,.88)]]
        rod(pts,r*.013,'copper' if i%2 else 'gold')
    lat([(.099,.895),(.116,.907),(.085,.922),(.074,.949),(.138,.955),(.10,.967),(.058,.979),(.032,1.025),(0,1.083)],'gold')
    if streamer: flag(x,y,z+h*1.04,r*1.33,r*.54,-16)
def pinnacle(x,y,z,r,h):
    profile(x,y,z,[(r,0),(r,h*.10),(.77*r,.14*h),(.68*r,.49*h),(r,.53*h),(r,.59*h)],'ivory',8,22.5)
    profile(x,y,z,[(1.13*r,.575*h),(.83*r,.65*h),(.10*r,.916*h)],'verdigris',8,22.5)
    profile(x,y,z,[(.28*r,.884*h),(.32*r,.93*h),(0,h)],'gold',8)

def bastion(x,y,r,end,needle,base=42,major=False,silk=False,mat='stone',roof='roof'):
    # Octagonal masonry with recessed gothic windows, corbelled gallery and lantern.
    n=12 if major else 8
    ang=180/n
    g=r*cos(radians(ang))
    top=end-2.91*r
    profile(x,y,base,[(r*1.11,0),(r*1.11,1),(r,.22*r+1),(r,end-base)],mat,n,ang)
    for z in (top-.6*r,top-.1*r,end-.42*r):
        profile(x,y,z,[(r,-.09*r),(1.071*r,-.027*r),(1.071*r,.042*r),(r,.074*r)],'ivory',n,ang)
    profile(x,y,end,[(r,-.4*r),(1.11*r,-.17*r),(1.12*r,-.131*r),(1.07*r,-.1*r),(1.07*r,-.062*r),(1.16*r,-.033*r),(1.16*r,.056*r)],'chalk',n,ang)
    turn(x,y,end-.096*r,1.086*r,.038*r,'gold',n,ang)
    if major:
        # Scalloped cornice on the high lanterns.
        profile(x,y,end,[(r*1.158,.047*r),(r*1.133,.063*r),(r*1.136,.088*r)],'gold',n,ang)
        for i in range(n):
            a=360*i/n+ang
            px,py=at(x,y,r*1.03,a)
            profile(px,py,end,[(.018*r,-.61*r),(.085*r,-.46*r),(.095*r,-.25*r),(.14*r,-.22*r),(.142*r,-.09*r)],'ivory',8)
        if base==42 and top>51:
            profile(x,y,base,[(r*1.19,.85),(r*1.19,1.04),(r*1.099,1.29),(r*1.09,1.68),(r*1.01,2.2)],'sand',n,ang)
            for i in range(n):
                a=360*i/n+ang
                px,py=at(x,y,r*1.001,a)
                profile(px,py,base,[(r*.154,1.1),(r*.153,1.44),(r*.115,2.73),(r*.074,3.33),(r*.068,top-base-.71*r),(r*.115,top-base-.56*r)],'sand',8)
    midH=top-base-.85*r
    for i in range(n):
        a=360*i/n
        lancet(*at(x,y,g,a),top+.12*r,.34*r if major else .445*r,2.06*r,a,i%3==1,1 if major else 0)
        if major:
            px,py=at(x,y,r,a+ang)
            profile(px,py,top,[(.114*r,0),(.093*r,.17*r),(.069*r,.21*r),(.069*r,2.20*r),(.115*r,2.26*r),(.11*r,2.57*r)],'ivory',8)
        if midH>4 and (i%2==0 or major):
            lancet(*at(x,y,g,a),top-.9*r-min(1.38*r,midH-.47*r),r*.26,min(1.38*r,midH-.47*r),a,i%4==2,0)
        if major and base==42 and end-base>5.8*r:
            lancet(*at(x,y,g,a),44.85,r*.315,5.78,a,i%4==2,0)
        elif major and midH>5 and end-base<=5.8*r:
            box(*at(x,y,g+.08,a),top-.70*r,r*.45,.33,.32,'ivory',a)
    spire(x,y,end+.054*r,1.113*r,needle,roof,8 if major else 0,silk)
    if major:
        for i in range(4):
            a=90*i+45
            mx,my=at(x,y,r*1.014,a)
            profile(mx,my,end,[(.025*r,-1.44*r),(.168*r,-1.15*r),(.19*r,-1.1*r),(.20*r,-.92*r)],'sand',8)
        for i in range(4):
            a=90*i+45
            px,py=at(x,y,r*1.01,a)
            pinnacle(px,py,end-.95*r,.195*r,r*2.67)
        for i in range(4):
            a=90*i
            px,py=at(x,y,r*1.012,a)
            profile(px,py,end,[(.08*r,-.3*r),(.214*r,-.11*r),(.23*r,.06*r),(.25*r,.084*r),(.25*r,.59*r),(.31*r,.60*r)],'stone',8,22.5)
            lancet(*at(x,y,r*1.23,a),end+.094*r,r*.169,.405*r,a,True,0)
            profile(px,py,end+.583*r,[(.312*r,0),(.279*r,.092*r),(.032*r,.69*r)],'verdigris',8,22.5)
            ball(px,py,end+1.276*r,.05*r,'gold')

section('dais')
for r,z,h,m in [(34.85,42.19,.48,'foundation'),(34.45,42.57,.32,'taupe'),(33.85,42.80,.33,'stone')]:
    turn(0,0,z,r,h,m,48)
for i in range(7):
    box(0,-33.4+.61*i,42.439+.1*i,15.9-.27*i,.76,.95+.2*i,'ivory',bevel=.042)
box(0,-25,43.36,14.2,8.9,1.38,'stone')
for j in (-1,1):
    for i in range(4):
        turn(j*(7.5-.25*i),-33+1.24*i,43.52+.48*i,.29,2.73,'ivory',8)
        ball(j*(7.5-.25*i),-33+1.24*i,44.95+.48*i,.37,'bright')
    rod([(j*7.5,-33,44.75),(j*6.75,-29.28,46.19)],.18,'gold')
box(0,-25.8,44.081,4.8,7.50,.055,'claret')
for j in (-1,1):
    box(j*2.29,-25.8,44.12,.067,7.52,.03,'bright')

def hall(x,y,z,w,d,h,cap,axis=0,mat='stone'):
    box(x,y,z+h/2,w,d,h,mat,axis,.21)
    for rise,ext,th,material in [(1.8,.85,1.29,'sand'),(h-.96,.45,.72,'ivory'),(h-.35,.93,.44,'ochre'),(h-.02,1.32,.36,'chalk'),(h+.19,1.37,.145,'bronze')]:
        box(x,y,z+rise,w+ext,d+ext,th,material,axis,.038)
    outline=[(-w*.548,0),(-w*.548,.17),(-w*.49,cap*.099),(-.355*w,cap*.26),(-.042*w,cap),(.042*w,cap),(.355*w,cap*.26),(.49*w,cap*.099),(.548*w,.17),(.548*w,0)]
    face(x,y,z+h+.24,outline,d+.66,'roof',axis)
    box(x,y,z+h+cap+.38,w*.089,d+.8,.45,'gold',axis)
    for j in (-1,1):
        for hh,rr in ((.26,.359),(.55,.236),(.82,.122)):
            box(*at(x,y,0,axis,w*rr*j),z+h+.24+cap*hh,.28,d+.82,.29,'verdigris',axis)
section('choir')
hall(0,0,42,17,46,28,13)
hall(0,3,42,16,46,21,10,90,'sand')
hall(0,16,42,13,40,17,8.5,90)
for side in [-1,1]:
    for k in range(6):
        py=-18.6+5.8*k
        lancet(8.57*side,py,57,2.93,10,side*90,k%3==2,2)
        lancet(8.57*side,py,46.7,2,7,side*90,k%3==1,1)
        px=side*8.63
        box(px,py-2.48,56,1.3,1.08,28,'ivory',0,.11)
        pinnacle(px,py-2.48,69.6,.71,6.8)
        # Paired curvilinear flying buttresses on the aisle.
        if k<3:
            pp=[(8.63,65),(13.82,57.17),(13.82,53.66),(12.98,54.12),(12.39,56.56),(11.50,58.33),(10.42,59.52),(8.63,60.29)]
            face(0,py-2.48,0,[(side*a,b) for a,b in pp],.99,'stone')
            rod([(side*8.6,py-2.48,65.07),(side*13.82,py-2.48,57.21)],.19,'ivory')
            box(13.68*side,py-2.48,49.75,1.41,1.49,15.47,'sand',bevel=.12)
            pinnacle(13.68*side,py-2.48,56.12,1,7.91)
    for k in range(4):
        lancet(22.9*side,-2.46+3.55*k,50,2.23,10.38,side*90,k==1,1)
    for k in range(3):
        lancet(19.91*side,11.49+k*3.95,45,2.4,11,side*90,k==1,1)
for i in range(7):
    lancet(-17.4+5.8*i,22.51,45,2.7,10.8,180,i%2==0,1)
    pinnacle(-17.4+5.8*i,22.51,58,.78,6)
section('portal')
# Gable screen, layered carved portal and a gilt rose window.
face(0,-23,42,[(-8.93,0),(-8.93,27.9),(0,42.6),(8.93,27.9),(8.93,0)],1.79,'stone')
for j in [-1,1]:
    rod([(0,-24.12,84.88),(j*9.67,-24.12,69.16)],.42,'ivory',8)
    rod([(0,-24.12,83.7),(j*9.47,-24.12,68.2)],.17,'gold')
    for a in [0,1]:
        x=j*(7.8-a*.99)
        box(x,-24.18,56.87,.99,.99,28.83,'ivory',0,.08)
        pinnacle(x,-24.18,69.86,.76,8.15-a*2.)
    banner(5.94*j,-24.49,63.86,1.45,9.95)
for index,(w,h,m) in enumerate([(10.25,21,'ivory'),(9.46,20.15,'sand'),(8.61,19.17,'chalk'),(7.89,18.37,'bronze'),(7.62,17.96,'gold'),(7.28,17.42,'slate'),(6.66,16.85,'wood')]):
    pointed(0,-24.04-index*.245,44,w,h,.36,m,0)
for side in (-1,1):
    for i in range(3):
        px=side*(4.18+i*.57)
        profile(px,-25.38,44,[(.43,0),(.43,.86),(.31,1.05),(.25,1.42),(.25,10.15),(.4,10.44),(.41,10.9)],'chalk',12)
        pinnacle(px,-25.38,54.95,.35,6.4-i)
    for i in range(5):
        # Hinges and fixings across each leaf of the door.
        for j in range(3):
            ball(side*(.44+.53*i),-25.958,45.04+4.28*j,.074,'gold')
    for i in range(3):
        box(side*1.54,-25.78,45.04+i*4.28,3.05,.27,.23,'bronze')
        ball(side*2.83,-25.96,45.04+i*4.28,.14,'bright')
    box(side*3.23,-25.7,49.91,.17,.16,11.47,'gold')
    for i in range(4):
        box(side*(.52+i*.73),-25.68,49.27,.14,.24,9.66,'bronze')
    rim(side*.55,-25.93,48.42,.31,.079,'bright')
box(0,-25.83,52.2,.17,.24,15.93,'gold')
sun(0,-25.99,56,2.33)
put('rose','cylinder','5.65 .5 48',(0,-23.94,69.14),'glass',(90,0,0))
for r,s,m in [(5.72,.43,'chalk'),(5.29,.155,'bronze'),(5.04,.16,'gold'),(3.83,.115,'gold'),(1.43,.26,'ivory')]:
    rim(0,-24.28,69.14,r,s,m)
for i in range(16):
    a=i*pi/8
    sc,cs=sin(a),cos(a)
    rim(sc*3.07,-24.37,69.14+cs*3.07,.563,.109,'ivory')
    rod([(sc*1.4,-24.46,69.14+cs*1.4),(sc*4.99,-24.46,69.14+cs*4.99)],.116,'gold')
    ball(sc*4.46,-24.37,69.14+cs*4.46,.292,'glow' if i%2 else 'sky')
sun(0,-24.5,69.14,1.25)
for i in range(32):
    angle=(i+.5)*pi/16
    x,z=5.68*sin(angle),69.14+5.68*cos(angle)
    ball(x,-24.704,z,.148,'gold' if i%2 else 'bronze')
for j in (-1,1):
    for i in range(6):
        x=j*(.89+i*1.47)
        z=84.77-abs(x)*1.62
        pinnacle(x,-24.12,z-.48,.359,1.86)
    # Arc lights at the portal.
    xp=5.06*j
    rod([(xp,-25.6,49.44),(xp,-26.85,49.44),(xp,-26.85,49.87)],.087,'bronze')
    turn(xp,-26.85,49.85,.55,.23,'gold',8)
    turn(xp,-26.85,50.59,.42,1.28,'glow',8)
    profile(xp,-26.85,51.22,[(.6,0),(.6,.14),(.22,.49),(.044,.74)],'bronze',8)
    ball(xp,-26.85,52.03,.103,'bright')
    for a in (45,135,225,315):
        turn(*at(xp,-26.85,.429,a),50.6,.046,1.33,'bronze',6)
pinnacle(0,-23.94,83.53,1.01,8.92)
sun(0,-24.33,79.1,1.44)
section('lantern')
# An octagonal lantern, eight carved shafts and the astronomer's solar crown.
bastion(0,3,9.62,104.7,27.8,60,True,False,'stone','roof')
for i in range(8):
    a=i*45+22.5
    x,y=at(0,3,10.1,a)
    bastion(x,y,1.723,95.96+4.53*(i%2),12.42+1.1*(i%2),65,False,False,'ivory','verdigris')
    banner(*at(x,y,1.94,a),87.9,1.72,10.24,a)
    for z in (78.35,87.35):
        turn(x,y,z,1.846,.214,'gold',12)
    for j in [-1,1]:
        box(*at(x,y,2.02,a,j*.775),82.89,.046,.044,9.81,'gold',a)
    profile(x,y,65,[(1.13,0),(2.03,3),(1.89,4)],'sand',12)
turn(0,3,135.29,.313,10.15,'bronze')
for i in range(8):
    x,y=at(0,3,2.33,45*i)
    rod([(0,3,129.73),(x,y,133.96),(x,y,135.25),(0,3,137.64)],.13,'gold',8)
    ball(x,y,134.61,.326,'bright')
for j in range(4):
    rim(0,3,132.52+j*1.02,1.867+.14*j,.088,'bronze',0,0,0)
ball(0,3,135.15,1.17,'gold')
for rx,ry,az,r in [(90,0,0,4.28),(62,0,51,3.89),(62,0,-51,3.89),(0,0,0,3.6)]:
    rim(0,3,139.48,r,.18,'gold',rx,ry,az)
ball(0,3,139.48,1.62,'glow')
for i in range(12):
    a=i*pi/6
    ball(4.28*sin(a),3,139.48+4.28*cos(a),.28,'bright')
sun(0,3,144.18,1.37)

section('campaniles')
for x,y,r,end,h,streamer,m in [
    (-14.9,11.3,5.62,96,24,True,'verdigris'),(14.62,12.66,4.98,86.4,27.63,False,'roof'),
    (-24.9,2.57,4.82,78,22,True,'roof'),(25.57,1.29,5.77,71.51,18.8,True,'verdigris'),
    (-9.21,-20.19,3.85,74.6,22.5,True,'roof'),(9.21,-20.19,3.85,74.6,22.5,True,'roof'),
    (0,24.15,5.481,84.22,19.4,False,'verdigris')]:
    bastion(x,y,r,end,h,42,True,streamer,'stone',m)
for side in [-1,1]:
    for x,y,r,e,h in [(18.7,-12,3.22,67,16),(24.2,-13.7,2.48,60,13),(21.33,18.5,3.72,72,18),(12.22,24.7,2.64,65,16),(3.25,26.65,2.47,68,13)]:
        bastion(side*x,y,r,e,h,42,False,False,'ivory','verdigris')
section('cloisters')
for side in [-1,1]:
    hall(19.12*side,-6,42,7.57,16,13.2,5.6)
    hall(18.91*side,8.28,42,6.3,20,10,6.5,90)
    for j in range(5):
        lancet(side*22.86,-11.89+2.57*j,45,1.55,7.41,side*90,j%3==0,1)
    for j in range(7):
        lancet(side*(10.72+2.68*j),11.38,44.65,1.67,6.01,180,j%4==0,0)
    for x,y in ((25,-6),(21,-17),(17,-22),(13,-25),(8,-28),(3,29),(25,15)):
        turn(side*x,y,43.52,1.28,1.44,'sand',12)
        profile(side*x,y,43.69,[(.54,0),(1.12,2),(.97,4.55),(.39,7.11),(0,7.91)],'green',10)
print('TOTAL',parts)
Path(__file__).with_suffix('.forge').write_text('\n'.join(lines)+'\n')
