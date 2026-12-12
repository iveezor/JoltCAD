"""Pixel Purr — a pocket arcade on a corner in a miniature city.

Run with Python 3.11+ in a new directory. The resulting arcade.forge
document is editable by itself. Coordinates are in metres, with Z up.
"""
import math
from pathlib import Path
import random
import sys

rng = random.Random(1387)
lines = ['// PIXEL PURR   /   After school, one last round']
colors = {
    'ink':'20183F', 'night':'10102A', 'plum':'4D337C', 'violet':'7152DA',
    'grape':'9D70F1', 'lilac':'C8ADFF', 'berry':'BE317B', 'rose':'FF548D',
    'melon':'FFA1AE', 'orange':'FF8833', 'gold':'FFBD2A', 'vanilla':'FFF4BE',
    'ice':'EFFDF2', 'rubber':'42396B', 'slate':'65618E', 'mist':'9995BF',
    'concrete':'B8B5D3', 'road':'454567', 'asphalt':'5B597C', 'storm':'301D56',
    'glass':'2C4176', 'glass2':'355BAC', 'sky':'4F90DE', 'sea':'16758F',
    'teal':'15CDBB', 'lime':'ACEC47', 'fern':'1EB581', 'jade':'168979',
    'neonPink':'FF49AF', 'neonLemon':'FFE84B', 'neonMilk':'FFFAEE',
    'neonMint':'68FFE1', 'neonPeach':'FF8260', 'neonLilac':'D196FF',
    'neonRed':'FF3656', 'neonBlue':'55CBFF'
}
for name, color in colors.items():
    lines.append(f'mat {name} {color} .04 .35')

def f(n):
    return f'{n:.5f}'.rstrip('0').rstrip('.') or '0'

def point(p):
    return ','.join(map(f,p))

def section(group):
    global prefix
    prefix = group
    lines.append('\n// ' + group)

serial = {}
def put(kind, label, geo, at, rot, color):
    stem = prefix + '.' + label
    serial[stem] = serial.get(stem,0)+1
    key = stem + '.' + str(serial[stem])
    line = f'{kind} {key} {geo} @{point(at)}'
    if any(rot):
        line += ' ^'+point(rot)
    lines.append(line+' :'+color)
    return key

class Frame:
    """Local storefront axes. The front faces -Y before rotation."""
    def __init__(self, x=0, y=0, z=0, yaw=0):
        self.center = x,y,z
        self.yaw = yaw
        self.c, self.s = math.cos(math.radians(yaw)), math.sin(math.radians(yaw))

    def pos(self,x,y,z):
        a,b,c=self.center
        return a+self.c*x-self.s*y,b+self.s*x+self.c*y,c+z

    def offset(self,x,y,z,yaw=0):
        return Frame(*self.pos(x,y,z), self.yaw+yaw)

    def obj(self,kind,n,geo,x,y,z,m,r=(0,0,0)):
        return put(kind,n,geo,self.pos(x,y,z),(r[0],r[1],self.yaw+r[2]),m)

    def box(self,n,x,y,z,w,d,h,m,b=0,r=(0,0,0),s=2):
        dims=' '.join(map(f,(w,d,h)))
        if b:
            dims += ' '+f(min(b,min(w,d,h)*.47))+' '+str(s)
        self.obj('box',n,dims,x,y,z,m,r)

    def cyl(self,n,x,y,z,a,h,m,r=(0,0,0),s=16):
        self.obj('cylinder',n,f'{f(a)} {f(h)} {s}',x,y,z,m,r)

    def dot(self,n,x,y,z,a,m,b=None,c=None,s=12):
        k=self.obj('sphere',n,f'{f(a)} {s} {s//2}',x,y,z,m)
        if b or c:
            lines.append(f'scale {k} 1 {f(b or 1)} {f(c or 1)}')

    def tube(self,n,m,a,*pts,s=8):
        geo=f(a)+' '+str(s)+' '+' '.join(point(p) for p in pts)
        self.obj('tube',n,geo,0,0,0,m)

    def torus(self,n,x,y,z,a,b,m,r=(90,0,0),s=20):
        self.obj('torus',n,f'{f(a)} {f(b)} {s} 8',x,y,z,m,r)

    def pixels(self,n,x,y,z,grid,cw,ch,depth,palette,gap=0):
        """RLE-merged extruded rows, anchored at the image center."""
        width=max(map(len,grid))
        for j,row in enumerate(grid):
            i=0
            while i<len(row):
                k=i+1
                while k<len(row) and row[k]==row[i]:
                    k+=1
                if row[i] in palette:
                    self.box(n,x+(i+k-width)*cw/2,y,z+((len(grid)-1)/2-j)*ch,
                             (k-i)*cw-gap,depth,ch-gap,palette[row[i]])
                i=k

world=Frame()
B,C,T,D=world.box,world.cyl,world.tube,world.dot
face=(90,0,0)

section('block')
B('floatingBase',0,0,.115,10.6,9.6,.23,'ink',.105,s=3)
B('lowerReveal',0,0,.23,10.5,9.5,.075,'grape',.03)
B('tarmac',0,0,.328,10.56,9.56,.15,'road',.06)
B('footpath',-.73,.73,.446,8.97,8.03,.14,'slate',.065)
for i in range(14):
    for j in range(13):
        x,y=-4.86+i*.635,-2.95+j*.612
        if -3.1<x<2.25 and -1.38<y<2.8:
            continue
        B('paving',x,y,.51,.626,.603,.055,rng.choice(('concrete',)*4+('mist',)),.013,s=1)
for i in range(22):
    B('curb',-4.99+i*.407,-3.252,.498,.397,.13,.184,'lilac',.015,s=1)
for i in range(19):
    B('curb',3.695,-2.986+i*.405,.498,.13,.396,.184,'lilac',.015,s=1)
for i in range(6):
    B('crossing',-.47+(i-2.5)*.43,-4.024,.408,.273,1.255,.01,'ice')
for x in (-4.3,-2.95,1.72,2.95):
    B('line',x,-4.13,.408,.75,.08,.01,'gold')
for y in (-2.3,-.93,.44,1.81,3.18,4.35):
    B('line',4.48,y,.408,.08,.82,.01,'gold')
B('edge',-1,-3.464,.408,8.36,.06,.01,'vanilla')
B('edge',3.94,.84,.408,.06,7.55,.01,'vanilla')
for x,y in ((-3.7,-3.81),(4.47,-3.4),(4.846,1.825)):
    C('access',x,y,.414,.27,.021,'ink',s=24)
    C('access',x,y,.428,.23,.014,'slate',s=24)
    for k in range(-2,3):
        B('grate',x,y+.063*k,.441,.33-.036*abs(k),.031,.015,'ink')
for x in (-4.69,-2.47,1.56,2.94):
    C('post',x,-3.07,.868,.053,.709,'gold')
    C('cap',x,-3.07,1.2,.062,.06,'ice')
    for z in (.9,1.08):
        C('reflector',x,-3.07,z,.056,.074,'ink')

section('shop')
B('foot',-.45,.675,.639,6.07,4.82,.199,'berry',.06)
B('foundation',-.45,.675,2.006,6,4.75,2.67,'violet',.086)
B('shade',-.45,-1.712,1.936,5.76,.069,2.322,'ink',.03)
B('shopfront',-.45,-1.76,1.957,5.55,.038,2.187,'glass')
for x in (-3.337,-1.157,.257,2.429):
    B('pier',x,-1.758,1.967,.189,.251,2.671,'rose',.032)
    B('light',x,-1.896,1.971,.051,.055,2.315,'neonPeach',.023)
    B('shoe',x,-1.763,.77,.237,.29,.46,'ink',.03)
    B('trim',x,-1.768,.978,.243,.296,.053,'gold',.02)
for x in (-.763,-.137):
    B('slider',x,-1.808,1.73,.598,.075,2.198,'teal',.03)
    B('door',x,-1.861,1.79,.526,.038,1.936,'glass2',.012)
    B('glint',x-.08,-1.885,2.423,.099,.014,.6,'sky',r=(0,31,0))
    B('glint',x+.027,-1.885,2.431,.033,.014,.612,'sky',r=(0,31,0))
    B('stripe',x,-1.899,1.618,.525,.026,.127,'neonPink')
    B('kick',x,-1.896,.93,.524,.025,.144,'teal')
    B('pull',x+(.213 if x<-.45 else -.213),-1.928,1.626,.035,.066,.39,'vanilla',.016)
for x in (-2.24,1.34):
    for k in range(5):
        B('pane',x+(k-2)*.376,-1.799,2.806,.347,.05,.382,('neonLilac','neonMint')[k%2],.019)
B('threshold',-.45,-2,.612,1.49,.52,.15,'lilac',.04)
B('rug',-.45,-2.3,.56,1.33,.491,.046,'berry',.018)
for j in range(3):
    B('step',-.45,-2.479+j*.064,.586,.925,.025,.014,'melon')
B('lintel',-.45,-1.914,2.906,1.39,.168,.304,'teal',.042)
for j in (-1,0,1):
    B('beacon',-.45+j*.365,-2.006,2.903,.285,.061,.158,'neonLemon',.017)

section('arcade')
def machine(q,body,accent,button):
    b=q.box
    b('stand',0,0,.078,.832,.75,.155,'ink',.036)
    b('mid',0,0,.529,.737,.675,.817,body,.046)
    b('panel',0,-.347,.554,.575,.053,.561,'ink',.018)
    b('coin',0,-.392,.607,.287,.084,.286,'slate',.038)
    for i in (-1,1):
        b('slot',.068*i,-.443,.651,.061,.028,.119,'neonPeach',.008)
        b('slot',.068*i,-.462,.654,.021,.019,.085,'night')
        b('button',.068*i,-.446,.542,.059,.033,.042,'gold',.008)
        b('rail',.378*i,0,1.094,.063,.655,1.804,body,.027)
        b('decal',.378*i,-.334,1.252,.046,.029,1.403,accent)
    b('top',0,0,1.953,.814,.708,.285,body,.045)
    b('panel',0,-.357,1.963,.714,.054,.199,'ink',.02)
    for j in range(5):
        b('marquee',(j-2)*.123,-.393,1.964,.093,.037,.11,accent if j%2 else button,.017)
    b('screen',0,-.073,1.4,.707,.47,.842,'night',.073,(-10,0,0))
    b('tube',0,-.306,1.433,.61,.084,.52,'glass',.039,(-10,0,0))
    for j in range(3):
        for i in range(4):
            b('brick',(i-1.5)*.116,-.344+j*.01,1.492+j*.058,.091,.034,.04,
              (accent,button,'neonMilk')[j])
    b('paddle',.019,-.384,1.262,.149,.02,.036,'neonMilk')
    b('ball',-.062,-.368,1.367,.042,.02,.042,button)
    b('console',0,-.364,.963,.848,.431,.145,'ink',.042)
    b('controller',0,-.365,1.032,.79,.375,.043,accent,.019)
    q.cyl('stick',-.218,-.424,1.136,.022,.183,'slate')
    q.dot('ball',-.218,-.424,1.237,.073,'rose')
    for i in range(3):
        q.cyl('key',.046+i*.092,-.475+i*.033,1.072,.038,.043,('rose','gold','teal')[i])
    b('underlight',0,-.589,.982,.654,.033,.03,'neonMilk')
for i,x in enumerate((-2.747,-1.791,.891,1.847)):
    machine(Frame(x,-2.132,.544),('gold','teal','rose','grape')[i],
            ('neonPink','neonLemon','neonMint','neonPink')[i],
            ('neonBlue','neonPink','neonLemon','neonMint')[i])

section('fascia')
B('lip',-.45,.66,3.254,6.41,5.133,.265,'ink',.075)
B('trim',-.45,.66,3.297,6.45,5.155,.098,'neonMint',.029)
B('gallery',-.45,.847,4.27,5.97,4.373,1.853,'berry',.082)
B('cap',-.45,.748,5.184,6.35,4.932,.204,'ink',.066)
B('stripe',-.45,.729,5.288,6.34,4.934,.106,'gold',.035)
B('lip',-.45,.69,5.387,6.5,5.081,.148,'rose',.053)
B('membrane',-.45,.77,5.477,6.036,4.481,.068,'violet',.022)
B('canopy',-.45,-2.098,3.054,6.451,.891,.117,'ink',.061)
for i in range(19):
    m=('rose','vanilla')[i%2]
    x=-.45+(i-9)*.338
    B('fabric',x,-2.276,3.206,.34,.881,.117,m,.019,(18,0,0))
    B('fringe',x,-2.69,2.993,.338,.082,.175,m,.012)
    C('scallop',x,-2.69,2.912,.162,.08,m,face,s=20)
B('sign',-.45,-1.973,4.316,6.551,.544,1.961,'ink',.174,s=4)
B('keyline',-.45,-2.25,4.316,6.408,.156,1.841,'neonPink',.076,s=4)
B('face',-.45,-2.322,4.316,6.294,.165,1.686,'ink',.073,s=3)
B('bulbStrip',-.45,-2.408,3.664,6.249,.061,.259,'berry',.026)
font={
    'A':('01110','11011','10001','11111','10001','10001','10001'),
    'R':('11110','10001','10001','11110','10100','10010','10001'),
    'C':('01111','11000','10000','10000','10000','11000','01111'),
    'D':('11110','10001','10001','10001','10001','10001','11110'),
    'E':('11111','10000','10000','11110','10000','10000','11111')
}
for i,letter in enumerate('ARCADE'):
    for j,(dc,dy,m) in enumerate(((.033,0,'berry'),(0,-.061,'neonLemon'))):
        world.pixels(letter,-.45+(i-2.5)*.962+dc,-2.461+dy,4.444-dc*2,
                     font[letter],.148,.157,.118 if not j else .064,{'1':m})
for x in (-3.428,2.528):
    for j in range(7):
        C('pin',x,-2.432,3.996+j*.148,.042,.071,'neonMint',face,s=10)

section('side')
side=Frame(2.556,.675,.54,90)
b=side.box
for i in range(4):
    x=(i-1.5)*1.038
    b('window',x,-.014,3.738,1.04,.14,1.528,'ink',.046)
    for j in (-1,1):
        b('glass',x+.239*j,-.106,3.747,.418,.103,1.39,
          ('neonLemon','neonPeach','neonMint','neonPink')[i],.029)
        b('gleam',x+.22*j,-.162,3.929,.075,.018,.601,'vanilla',r=(0,26,0))
    b('transom',x,-.165,4.049,1.022,.072,.075,'ink',.012)
b('walkway',.123,-.397,2.884,4.603,.739,.154,'grape',.05)
for j in range(15):
    side.cyl('balustrade',-1.962+j*.302,-.718,3.278,.023,.724,'ink',s=10)
for z,m in ((3.059,'ink'),(3.578,'ink'),(3.647,'teal')):
    b('rail',.15,-.726,z,4.324,.068,.066,m,.027)
for j in range(12):
    b('planter',-.53+j*.087,-.536,3.017,.076,.237,.22,'ice')
    side.dot('ivy',-.53+j*.088,-.582,3.165+rng.random()*.124,.139,
             rng.choice(('jade','lime','fern')),s=8)
for u in range(4):
    x=1.201+u*.179
    side.tube('pipe','lilac' if u%2 else 'teal',.047,
              (x,-.066,.054),(x,-.066,1.671),(x+.132,-.066,1.813),
              (x+.132,-.066,2.665))
    for z in (.308,1.493,2.042):
        side.cyl('cuff',x+(.132 if z>1.8 else 0),-.066,z,.071,.087,'ink')
for i in range(2):
    q=side.offset(1.482,-.174,.809+i*.767)
    q.box('aircon',0,0,0,1.02,.345,.668,'lilac',.04)
    q.cyl('vent',-.123,-.207,0,.272,.075,'ink',face,24)
    q.torus('fan',-.123,-.255,0,.196,.017,'slate')
    q.cyl('fan',-.123,-.248,0,.063,.042,'mist',face)
    for j in range(7):
        a=math.radians(j*360/7)
        q.box('grille',-.123+.132*math.sin(a),-.253,.132*math.cos(a),.022,.029,.21,
              'mist',r=(0,j*360/7,0))
    for j in range(5):
        q.box('slot',.307,-.187,(j-2)*.057,.192,.034,.025,'slate')
for k in range(2):
    q=side.offset(-1.561+k*1.266,-.398,0)
    m=('teal','rose')[k]
    q.box('drinks',0,0,1.034,1.197,.731,2.035,m,.063)
    q.box('toe',0,0,.088,1.208,.717,.163,'ink',.042)
    q.box('menu',0,-.382,1.501,1.072,.097,.89,'night',.029)
    for j in range(3):
        for i in range(6):
            x=(i-2.5)*.162
            z=1.242+j*.26
            q.cyl('soda',x,-.461,z,.061,.162,('neonPeach','neonLemon','neonMint',
                       'neonLilac','neonMint','neonPink')[(i+j)%6],s=10)
            q.cyl('lid',x,-.461,z+.079,.05,.023,'ice',s=10)
            q.box('key',x,-.484,z-.131,.073,.048,.036,'neonMilk')
        q.box('shelf',0,-.456,z-.101,1.032,.088,.04,'lilac')
    q.box('coin',.247,-.389,.862,.446,.083,.22,'ink',.026)
    q.box('key',.363,-.439,.882,.136,.035,.029,'neonMint')
    q.cyl('handle',.136,-.455,.869,.073,.073,'gold',face)
    q.box('slot',0,-.396,.428,.838,.099,.278,'ink',.04)
    q.box('strip',0,-.467,.467,.771,.053,.095,'slate',.016)
    q.pixels('star',-.314,-.392,.854,['00100','01110','11111','01110','10101'],
             .064,.068,.067,{'1':'neonLemon'})

section('vertical')
q=Frame(3.045,-1.705,3.945,70)
q.box('cabinet',0,0,0,.951,.361,3.476,'ink',.143,s=3)
q.box('perimeter',0,-.183,0,.846,.135,3.351,'neonMint',.055)
q.box('field',0,-.247,0,.763,.115,3.268,'plum',.05)
kana=[
    ['00000101','00100101','00100000','01111111','11000100','10000100','00001000','00010000','00100000'],
    ['0011']*7,
    ['00010000','00010000','00100000','00100000','00100100','01000010','01000010','11111111','00000001']]
for i,grid in enumerate(kana):
    q.pixels('games',-.084 if i==1 else 0,-.356,(1-i)*.923,grid,.081,.09,.129,
             {'1':'neonMilk'})
for z in (-1.481,1.481):
    q.box('tick',0,-.338,z,.452,.091,.071,'neonPink',.028)

for z in (2.572,4.653):
    B('support',2.774,-1.623,z,.553,.116,.113,'ink',.033)

section('mascot')
# Each colored pixel has a thicker dark backing. The steel lattice
# keeps the silhouette free of visible supports in the main view.
for x in (-2.144,-.45,1.244):
    B('pedestal',x,-1.124,5.603,.366,.605,.227,'ink',.041)
    B('stanchion',x,-1.366,6.026,.142,.132,1.311,'slate',.024)
for z in (5.714,6.205,6.697):
    B('truss',-.45,-1.448,z,3.713,.138,.123,'ink',.018)
half=[
    '          kkkkkk',
    '    kk  kkllllll',
    '    kwkkllyyyyyy',
    '    kwwkkykkkkkk',
    '   kwppwkkwwwwww',
    '   kwpppwwwwwwww',
    '   kwppwwwwwwwww',
    '  kwwwwwwwwwwwww',
    '  kwwwwwwwwwwwww',
    ' kkwwwwkkkkwwwww',
    'kykwwwwkwwkwwwww',
    'kpkwwwwkwkkwwwww',
    'klkwwwwkkkkwwwww',
    'klkwwwwkkkkwwwwk',
    'klkwppppwwwwkwkk',
    'kpkwwwwwwwwwwkpp',
    'kykkwwwwwwwwwkpp',
    ' kk kwwwwwwwwwkk',
    '     kkkwwwwwwww',
    '        kkkkkkkk',
]
cat=[row+row[:-1][::-1] for row in half]
dx=.162
q=Frame(-.543,-1.816,6.931,8)
q.pixels('shell',0,0,0,cat,dx,dx,.418,{c:'ink' for c in 'klpyw'})
q.pixels('sprite',0,-.219,0,cat,dx,dx,.091,
         {'w':'neonMilk','y':'neonLemon','l':'neonMint','p':'neonPink'})
for x,z,m,r in [(-2.85,.29,'neonLemon',.127),(2.758,.669,'neonLemon',.143),
                (2.874,-.62,'neonMint',.084),(-2.29,1.104,'neonPink',.07)]:
    for y,s,c in ((.094,1.24,'ink'),(-.038,1,m)):
        q.pixels('spark',x,y,z,['00100','01110','11111','01110','00100'],
                 r*s,r*s*1.194,.163,{'1':c})

section('roof')
# A rooftop plant room with twin industrial fans, pipework and service ladder.
for x in (-2.139,-.571):
    B('plenum',x,1.288,5.829,1.444,1.365,.696,'mist',.064)
    B('panel',x,.605,5.844,1.277,.042,.503,'ink',.017)
    for i in range(7):
        B('vent',x,.567,5.649+i*.061,1.228,.062,.021,'concrete')
    C('extractor',x,1.288,6.198,.572,.078,'ink',s=32)
    C('hub',x,1.288,6.252,.117,.089,'slate',s=20)
    for i in range(10):
        a=i*math.pi/5
        B('blade',x+.3*math.cos(a),1.288+.3*math.sin(a),6.243,
          .408,.097,.036,'slate',.012,(0,0,i*36+19))
    for a in (.213,.325,.437,.549):
        world.torus('wire',x,1.288,6.311,a,.013,'lilac',(0,0,0),s=32)
    for j in range(3):
        B('crossbar',x,1.288,6.33,1.144,.03,.035,'mist',r=(0,0,60*j))
for j in range(3):
    x=1.344+j*.328
    T('duct',('grape','lilac','teal')[j],.105,(x,-.412,5.486),
      (x,-.412,5.718),(x,-.297,5.833),(x,1.114,5.833),
      (x,1.291,5.656),(x,1.291,5.486),s=12)
    for y in (.138,.91):
        C('collar',x,y,5.833,.124,.105,'ink',face)
B('hut',1.244,2.29,6.016,1.851,1.191,1.088,'grape',.065)
B('hutCap',1.244,2.29,6.555,1.998,1.302,.156,'ink',.057)
B('hutTrim',1.244,2.29,6.638,1.935,1.268,.076,'gold',.029)
B('inspection',1.255,1.691,6.03,1.383,.06,.72,'violet',.028)
for i in range(5):
    B('slit',2.171,2.273,5.83+i*.101,.051,.899,.046,'plum')
for k in range(3):
    B('slit',1.632,1.641,6.037+.083*k,.359,.035,.041,'ink')
for x in (-3.329,-1.44,.304,2.465):
    C('rail',x,3.014,5.795,.038,.742,'ink')
for z in (5.838,6.139):
    B('rail',-.415,3.014,z,5.821,.063,.063,'ink',.026)
for x in (2.259,1.628):
    T('ladder','lilac',.042,(x,3.327,.74),(x,3.327,5.711),(x,3.237,5.81),
      (x,3.126,5.811),(x,3.062,5.695),(x,3.062,5.442))
for j in range(15):
    C('rung',1.944,3.327,.896+.337*j,.028,.63,'mist',(0,90,0),s=10)
C('signal',1.582,2.392,6.792,.187,.26,'storm')
C('beacon',1.582,2.392,6.984,.127,.219,'neonRed')
D('cap',1.582,2.392,7.086,.127,'neonRed',1,.61)
for x,y in ((-.716,2.498),(-2.793,2.558)):
    C('mast',x,y,6.354,.041,1.748,'slate')
    for z,k in ((6.481,1),(6.791,-1),(7.114,1)):
        C('aerial',x,y,z,.019,.813,'ink',(0,90,0),s=8)
        C('tip',x+k*.395,y,z,.03,.053,'neonMint',(0,90,0),s=8)
# Fine metal outriggers behind the pixel stars.
for x,z in ((-2.85,.29),(2.758,.669),(2.874,-.62),(-2.29,1.104)):
    q.tube('brace','ink',.028,(x,.18,z),(x*.526,.219,z*.524))

section('service')
for frame,length,count in [(Frame(-.45,3.056,.54,180),5.765,5),(Frame(-3.455,.675,.54,-90),4.517,4)]:
    a=frame.box
    for i in range(count):
        x=(i-(count-1)*.5)*length/count
        for z in (1.499,3.745):
            a('bezel',x,0,z,1.067,.144,1.348,'ink',.05)
            for j in (-1,1):
                a('pane',x+.239*j,-.081,z,.422,.078,1.197,
                  ('glass2','glass','neonMint','neonPeach')[rng.randrange(4)],.029)
            a('sash',x,-.127,z+.203,1.031,.036,.062,'ink')
            a('drip',x,-.136,z-.676,1.077,.231,.095,'grape',.039)
    for z in (.301,.524,2.392):
        a('conduit',0,-.157,z,length,.078,.078,'teal',.03)
    for i in (-1,1):
        x=i*(length*.5-.12)
        frame.cyl('drain',x,-.211,2.421,.076,4.718,'slate')
        for j in range(5):
            frame.cyl('coupling',x,-.211,.24+j,.094,.101,'lilac')

section('sakura')
def tree(x,y,h,r):
    C('planter',x,y,.653,r*.576,.229,'ink',s=20)
    C('soil',x,y,.773,r*.514,.032,'jade',s=20)
    C('lip',x,y,.742,r*.609,.091,'gold',s=20)
    C('bark',x,y,(h+.773)*.5,.105,h-.723,'storm')
    for i in range(8):
        a=math.pi*i*.25
        ux,uy=math.cos(a),math.sin(a)
        T('branch','storm',.041,(x,y,h-.941),(x+ux*r*.29,y+uy*r*.29,h-.67),
          (x+ux*r*.433,y+uy*r*.433,h-.146))
    D('mass',x,y,h,r*.81,'berry')
    for i in range(30):
        az=i*2.4
        k=1.6*i/29-.711
        uz=math.sqrt(1-k*k)
        px,py=x+r*math.cos(az)*uz*.659,y+r*math.sin(az)*uz*.659
        pz=h+k*r*.697
        m='rose' if k<-.25 else ('rose','melon','melon')[rng.randrange(3)]
        if k>.57:
            m='melon'
        D('cluster',px,py,pz,r*rng.uniform(.31,.46),m,.91,.95,s=12)
        for j in range(3):
            a=az+rng.uniform(-.54,.54)
            D('bud',px+.325*r*math.cos(a)*uz,py+.325*r*math.sin(a)*uz,
              pz+.343*k*r,.073*r,('melon','neonPink','ice')[j],1,.89,s=8)
    for i in range(8):
        a=i*2.4
        D('shrub',x+math.cos(a)*r*.346,y+math.sin(a)*r*.346,.861,.163,
          ('jade','fern','teal')[i%3],.82,rng.uniform(.9,1.63),s=10)
tree(-4.239,-1.933,2.848,1.028)
tree(-4.239,2.818,2.532,.979)
tree(2.873,3.896,2.747,.939)
for x,y in ((-4.307,.095),(-4.307,1.09),(-2.788,4.054),
            (-1.698,4.054),(-.609,4.054),(.479,4.054),(3.005,1.998)):
    B('box',x,y,.811,.656,.732,.584,'plum',.064)
    B('rim',x,y,1.047,.709,.789,.146,'teal',.063)
    for i in range(7):
        a=i*2.4
        D('hedge',x+math.cos(a)*.243,y+math.sin(a)*.256,1.231,.19,
          ('fern','lime','jade')[i%3],1,rng.uniform(1.18,1.83),s=10)

section('street')
def pole(x,y,h):
    C('column',x,y,h*.5+.278,.081,h-.556,'ink')
    C('shoe',x,y,.971,.126,.854,'slate')
    for j in range(5):
        C('safety',x,y,.717+j*.141,.132,.079,'gold')
    for z in (1.43,2.731,h-1.82,h-.92):
        C('ring',x,y,z,.106,.076,'mist')
    for j in (-1,1):
        z=h-.728+.244*j
        B('arm',x,y,z,1.108,.097,.1,'ink',.043)
        for dx in (-.474,.47):
            C('isolator',x+dx,y,z+.09,.052,.192,'mist')
            C('ceramic',x+dx,y,z+.137,.08,.041,'lilac')
    C('cap',x,y,h,.09,.111,'neonPink')
pole(3.552,3.124,7.268)
pole(-3.632,3.683,6.618)
for i in range(3):
    pts=[]
    for j in range(19):
        t=j/18
        pts.append((-3.632+7.184*t+(-.466 if i==0 else .468),
            3.683-t*.559,6.316+t*.65-.47*(i==2)-math.sin(t*math.pi)*(.347+i*.103)))
    T('span','night',.018,*pts)
for x,y,h,dx in ((3.552,3.124,4.828,1.0),(-3.632,3.683,4.289,-.67)):
    T('light','ink',.051,(x,y,h-.668),(x,y,h),(x+.149*dx,y,h+.107),
      (x+dx,y,h+.107))
    B('lamp',x+dx,y,h+.048,.54,.337,.157,'plum',.071)
    B('lamp',x+dx,y,h-.032,.449,.28,.086,'neonLemon',.033)
    B('box',x,y-.144,h-.513,.442,.279,.579,'mist',.038)
    for k in range(3):
        B('slit',x,y-.292,h-.434-.083*k,.293,.029,.029,'ink')
C('crossing',3.477,-2.82,1.623,.071,2.204,'ink')
for j in range(5):
    C('crossing',3.477,-2.82,.725+j*.185,.083,.092,'gold')
B('signal',3.477,-2.828,2.468,.389,.234,.924,'ink',.093,s=3)
for j,m in enumerate(('neonMint','orange','berry')):
    C('signal',3.477,-2.981,2.187+j*.271,.113,.102,m,face,s=20)
    B('shade',3.477,-2.982,2.315+j*.271,.297,.171,.04,'ink',.017)
B('finial',3.477,-2.829,2.963,.396,.244,.077,'gold',.032)

section('scooter')
# This little electric moped is parked facing the junction.
s=Frame(4.137,-.272,.408,90)
for x in (-.548,.548):
    s.torus('tyre',x,0,.229,.178,.049,'night',s=24)
    s.cyl('rim',x,0,.229,.143,.098,'ice',face,s=24)
    s.cyl('hub',x,0,.229,.089,.131,'teal',face)
    for i in range(8):
        a=i*math.pi/4
        s.cyl('hole',x+.112*math.sin(a),0,.229+.112*math.cos(a),.017,.118,'rubber',face,s=8)
    s.cyl('axle',x,0,.229,.041,.203,'ink',face)
s.box('runningBoard',0,0,.246,.837,.317,.109,'teal',.048)
s.box('tread',-.039,0,.307,.527,.261,.041,'ink',.017)
s.box('battery',.427,0,.522,.664,.378,.379,'teal',.128,s=4)
s.box('reflector',.418,-.185,.524,.307,.063,.074,'vanilla',.029)
s.box('tail',.752,0,.577,.088,.239,.111,'neonRed',.043)
s.box('saddle',.377,0,.73,.638,.401,.143,'ink',.066,(0,-7,0),s=4)
s.box('rack',.697,0,.751,.349,.315,.045,'mist',.02)
s.box('topbox',.728,0,.947,.371,.374,.349,'gold',.069)
s.box('lid',.728,0,1.111,.391,.395,.075,'vanilla',.03)
s.box('lock',.728,-.197,1.026,.066,.03,.085,'ink',.011)
s.box('cowling',-.394,0,.589,.133,.362,.642,'teal',.061,(0,-21,0),s=4)
s.box('apron',-.552,0,.44,.408,.198,.126,'teal',.057,s=4)
for y in (-.094,.094):
    s.tube('strut','slate',.021,(-.55,y,.23),(-.423,y,.6))
s.cyl('column',-.474,0,.934,.038,.209,'ink')
s.cyl('handlebar',-.472,0,1.041,.029,.592,'rubber',face)
s.box('dash',-.5,0,1.045,.181,.311,.16,'teal',.074)
s.cyl('lens',-.593,0,1.046,.079,.06,'gold',(0,90,0))
s.cyl('beam',-.632,0,1.046,.057,.029,'neonMilk',(0,90,0))
for d in (-1,1):
    s.tube('mirror','ink',.014,(-.468,.178*d,1.044),(-.468,.213*d,1.131),
           (-.468,.276*d,1.198))
    s.dot('mirror',-.468,.296*d,1.206,.061,'mist',1,.793)
for x,y in ((4.076,1.362),(4.063,1.921),(-4.239,-2.951)):
    z=.539 if x<0 else .408
    B('caution',x,y,z+.041,.332,.333,.082,'ink',.031)
    world.obj('cone','cone','.145 .034 .418 16',x,y,z+.266,'orange')
    world.obj('cone','stripe','.104 .079 .085 16',x,y,z+.29,'ice')
for j in range(65):
    x,y=rng.choice(((-4.246,-2.082),(3.724,3.819),(-4.162,3.592)))
    x,y=x+rng.uniform(-.836,.838),y+rng.uniform(-1.486,1.067)
    if abs(x)>5.153 or abs(y)>4.64:
        continue
    z=.543 if -3.198<y and x<3.585 else .412
    B('petal',x,y,z,.043,.078,.011,rng.choice(('melon','rose','lilac')),
      .004,(0,0,rng.randint(0,180)),s=1)

section('posters')
for i in range(5):
    x=-1.582+i*.472
    side.box('frame',x,-.034,2.39,.448,.053,.543,'plum',.025)
    side.box('paper',x,-.073,2.395,.399,.046,.475,
             ('rose','teal','gold','violet','rose')[i],.018)
    grid=(['01010','11111','11111','01110','00100'],
          ['00100','01110','11111','01110','10101'])[i%2]
    side.pixels('picture',x,-.103,2.441,grid,.054,.047,.018,{'1':'vanilla'})
    side.box('caption',x,-.116,2.242,.254,.017,.046,'ink')

section('lights')
def save(filename):
    out=lines+[
        'sphere bulb .083 16 8 @-3.45,-2.507,3.664 :neonLemon',
        'array bulb 25 .25 0 0'
    ]
    with Path(filename).open('x',encoding='utf-8') as target:
        target.write('\n'.join(out)+'\n')

if __name__=='__main__':
    save(sys.argv[1] if len(sys.argv)>1 else 'arcade.forge')
