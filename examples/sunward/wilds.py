"""The islands of the Sunward Reach. Run with the Python standard library."""
from math import sin,cos,pi,atan2,hypot,degrees
import random
from pathlib import Path
base=Path(__file__).parent
rnd=random.Random(337)
R=rnd.uniform
C=rnd.choice
tau=pi*2
def v(*args):return ','.join(str(round(k,3)).removesuffix('.0') for k in args)
def f(k):return str(round(k,3)).removesuffix('.0')
mats=dict(cliff='6D665E',rock='807B71',face='574F4B',sill='BDA380',soil='69523C',chalk='B49373',grass='81924B',moss='687F43',tuft='98A44D',pine='154841',fir='275D46',sea='0B6F7C .45 .14',crown='40804C',cedar='39846A',leaf='7A9E43',ember='CB5A24',bark='5C3320',rust='A8391B',ochre='CE6938',glow='FFCB56',foam='DAFDF8',falls='91D5D4',snow='F9F6EE',slate='626371',mineral='74716B',shale='494D5A',gold='FFB43C .6 .25',ivory='FFE7B7',bronze='9F5D2B',coal='191E24',silk='E34518',linen='FFF0B6',silk2='AF2617')
def start(lbl):
 global L,n,group,instances
 group=lbl;n=0;instances={}
 L=['// Sunward Reach. '+lbl]+[f'mat w.{lbl}.{k} {val}' for k,val in mats.items()]
def end():
 print(group,n,len('\n'.join(L)))
 (base/(group+'.forge')).write_text('\n'.join(L)+'\n')
def piece(kind,mat,x,y,z,args,rot=(0,0,0),sc=None):
 global n
 n+=1
 tag='w.'+group+'.'+mat
 name=tag+'.'+str(n)
 key=(kind,args,mat)
 if key in instances and sc==None:
  cmd='copy '+instances[key]+' '+name
 else:
  cmd=kind+' '+name+' '+args+' :'+tag
  if sc==None:instances[key]=name
 L.append(cmd+' @'+v(x,y,z)+(' ^'+v(*rot) if any(rot) else ''))
 if sc:L.append('scale '+name+' '+v(*sc).replace(',',' '))
def box(m,x,y,z,w,d,h,ang=0):piece('box',m,x,y,z,f'{f(w)} {f(d)} {f(h)}',(0,0,ang))
def cone(m,x,y,z,r,s,h,k=9,ang=0):piece('cone',m,x,y,z,' '.join(map(f,(r,s,h,k))),(0,0,ang))
def blob(m,x,y,z,r,d,h):piece('sphere',m,x,y,z,'1 9 6',sc=(r,d,h))
def spire(m,x,y,z,r,h,k=7,tip=.68,offset=.5):
 a=R(0,tau);dr=R(.69,1.18)
 def profile(u,z,dx,dy):
  return f(z)+':'+':'.join(v(r*(dx+cos(tau*i/k)*u),r*(dy+dr*sin(tau*i/k)*u)) for i in range(k))
 dx,dy=R(-offset,offset),R(-offset,offset)
 piece('loft',m,x,y,z,' '.join([profile(1.0,0,0,0),profile(R(.69,1),h*.63,dx*.47,dy*.47),profile(tip,h,dx,dy)]),(0,0,degrees(a)))
rock=['cliff','cliff','face','rock','chalk','rock']
def island(x,y,z,r,main=False):
 cone('rock',x,y,(z-6)/2,r+4,r,z+6,48)
 cone('grass',x,y,z-.35,r+.15,r,.74,48)
 if main:cone('sill',x,y,z-.54,r+.49,r+.3,.67,64)
 for tier,m in enumerate([70,43,31] if main else [35,24]):
  for j in range(m):
   a=(j+R(-.28,.28))*tau/m
   rad=r+[0,3,8][tier]+R(0,2)
   if main and any(abs(a-b)<.075 for b in [4.18,5.245]):continue
   u,vv=x+cos(a)*rad,y+sin(a)*rad
   e=R(.69,1.) if tier==0 else (R(.19,.71) if tier==1 else R(.04,.26))
   h=z*e;w=R(2.7,6.3)
   spire(C(rock),u,vv,-4,w,h+4,6,.7,.36)
   if rnd.random()>.3:
    cone(C(['moss','grass','tuft']),u,vv,h-.39,w*.81,w*.68,.88,7)
    if rnd.random()>.41:treepoints.append((u,vv,h-.18,R(2,5)))
 for j in range(37):
  a=R(0,tau);rr=r+R(8,18)
  spire(C(rock),x+rr*cos(a),y+rr*sin(a),-2,R(.7,3),R(2.2,5),6,.58)
treepoints=[]
start('isles')
box('sea',0,0,-2,551,551,4)
island(0,0,42,46,True)
island(-75,-52,8,32)
island(74,-24,13,31)
for side in [-1,1]:
 ang=side*.532
 x,y=sin(ang),-cos(ang)
 for j in range(17):
  d=R(46,49)
  a=ang+R(-.063,.063)
  cone('falls',d*sin(a),-d*cos(a),20.5,R(.58,1.2),R(.32,.88),R(41,42.8),9)
 for j in range(23):
  blob('foam',x*R(45,56),y*R(46,55),R(-.6,.32),R(1.1,3.2),R(1,2.5),R(.55,1.67))
 box('sill',x*46,y*46,41.37,7.6,5,1,degrees(ang))
 box('falls',x*46,y*46,41.95,5.35,6,.27,degrees(ang))
# Natural quays above the approach road.
island(0,-202,42,36)
box('sill',0,-198,42,10,68,.29)
for side in [-1,1]:
 for j in range(10):
  box('chalk',6*side,-170-6*j,42.5,1.7,5.98,1)
  cone('ivory',6*side,-170-6*j,44,.47,.33,2,10)
  blob('glow',6*side,-170-6*j,45,.5,.5,.71)
  treepoints.append((side*9,-170-6*j,42,R(7,14)))
# Peripheral islands and forested headlands.
forests=[]
for a in range(21):
 th=-1.5+a*.286
 r=R(183,275)
 x,y=cos(th)*r,sin(th)*r
 if abs(x)<65 and y<0:continue
 for k in range(19):
  u,vv=x+R(-22,22),y+R(-22,22)
  h=R(4,29)*(1 if y>0 else .47);w=R(8,22)
  spire(C(rock),u,vv,-5,w,h+5,6,.58,.3)
  cone('moss',u,vv,h-1.56,w*.78,w*.51,4,9)
  forests.append((u,vv,h,w*.64))
end()
start('peaks')
for belt in range(3):
 for j in range(41):
  a=(j+R(-.42,.42))*tau/41
  r=R(376,450)+belt*180
  h=R(32,71)+belt*R(14,58)
  if sin(a)<-.15:h*=.62
  w=R(72,138)
  x,y=r*cos(a),r*sin(a)
  for k in range(7):
   u,vv=x+R(-.54,.54)*w,y+R(-.54,.54)*w
   top=h*R(.55,1.1)
   b=w*R(.36,.88)
   spire(C(['mineral','shale','slate','rock']),u,vv,-5,b,top+5,5,R(.012,.073),.63)
   if k==2 and top>105:spire('snow',u,vv,top*.66,b*.5,top*.4,5,.07,.25)
end()
def tree(x,y,z,h,mode):
 t=rnd.random()
 if mode=='spire' or t<.45:
  piece('lathe',C(['pine','fir','cedar']),x,y,z-.31,'7 '+ ' '.join(v(h*b,h*a) for b,a in [(.04,0),(.034,.17),(.124,.25),(.11,.56),(.065,.87),(0,1)]))
 elif mode=='peak':
  piece('lathe',C(['pine','fir','cedar']),x,y,z-.22,'6 '+ ' '.join(v(h*b,h*a) for b,a in [(.07,0),(.22,.18),(.12,.39),(.176,.41),(.078,.6),(.127,.62),(0,1)]))
 else:
  col=C(['leaf','crown','ember','cedar','leaf','fir'])
  cone('bark',x,y,z+.28*h,h*.061,h*.04,.58*h,7)
  for k in range(3):
   blob(col,x+R(-.26,.26)*h,y+R(-.25,.25)*h,z+h*R(.53,.79),h*R(.23,.37),h*.32,h*R(.28,.44))
start('groves')
for u,vv,h,w in forests:
 for j in range(6):
  th=R(0,tau);rr=w*R(0,.78)
  tree(u+rr*cos(th),vv+rr*sin(th),h,R(3.2,9.7),'peak')
for p in treepoints:tree(*p,'spire' if p[1]<-165 else 'orchard')
for j in range(150):
 a=R(.25,6.02);r=R(9,32)
 u,vv=cos(a)*r,-202+sin(a)*r
 if abs(u)>10:tree(u,vv,42,R(3,13),'orchard')
for j in range(55):
 a=R(0,tau)
 if abs(cos(a))>.15:tree(cos(a)*45.3,sin(a)*45.3,42,R(3,11),'spire')
end()
# Scarlets and cream. Ribbed lighter-than-air trading balloons with suspended baskets.
start('flotilla')
for i,(x,y,z,S) in enumerate([(-93,-37,91,1.17),(92,-91,59,.94),(134,40,94,1.12),(-130,55,70,.87),(-183,38,57,.63),(76,115,120,.79),(-56,-143,79,.83)]):
 def bz(a):return z+a*S
 for j in range(14):
  a=tau*j/14;u,vv=cos(a),sin(a)
  col=('silk' if i%3 else 'silk2') if j%2 else 'linen'
  profile=[(.51,-6.1,.63),(1.67,-3.2,1.52),(3.38,.3,2.22),(3.28,3.42,2.04),(2.1,5.55,1.58),(.5,6.66,.64)]
  def section(d,b,r):
   return f(S*b)+':'+':'.join(v(S*(d+cos(tau*k/9)*r),S*sin(tau*k/9)*r*.65) for k in range(9))
  piece('loft',col,x,y,z,' '.join(section(*p) for p in profile),(0,0,degrees(a)))
  if j%2==0:
   piece('tube','coal',x,y,z,f(S*.052)+' 5 '+v(u*2.74*S,vv*2.74*S,-3.4*S)+' '+v(u*1.06*S,vv*1.06*S,-9*S))
 for m,d,h,r1,r2 in [('gold',.33,1.04,5.54,5.57),('bronze',-8.85,2,1.08,1.42),('gold',-8,.29,1.54,1.54),('gold',-9.76,.28,1.2,1.2),('glow',-6.66,.85,.6,.41),('gold',6.84,.57,.81,.49)]:
  cone(m,x,y,bz(d),r1*S,r2*S,h*S,28)
end()
