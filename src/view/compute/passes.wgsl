// Input is prepared once from the selected camera. Each invocation writes
// exactly one independent output so repeated frames cannot race each other.
struct Datum { a:vec4f, b:vec4f, c:vec4f, d:vec4f }
@group(0) @binding(0) var<storage,read> source:array<Datum>;
@group(0) @binding(1) var<storage,read> palette:array<mat4x4f>;
@group(0) @binding(2) var<uniform> cfg:vec4u;
@group(0) @binding(3) var<storage,read_write> dest:array<vec4f>;
fn ao(i:u32, depth:f32)->f32 {
    let offsets=array<vec2i,8>(vec2i(-3,0),vec2i(3,0),vec2i(0,3),vec2i(0,-3),
        vec2i(2,2),vec2i(-2,2),vec2i(2,-2),vec2i(-2,-2));
    var sum=0.;
    let center=vec2i(vec2u(i%cfg.x,i/cfg.x));
    for(var j=0u;j<8u;j++){
        let q=center+offsets[j];
        if(all(q>=vec2i(0)) && all(q<vec2i(cfg.xy))){
            let dz=source[u32(q.y)*cfg.x+u32(q.x)].b.w-depth;
            if(dz>0.5){sum+=1./(1.+dz*dz*0.02);}
        }
    }
    return 1.-0.09*sum;
}
fn tonemap(c:vec3f)->vec3f{
    let x=c/(1.+c);
    return select(1.055*pow(max(x,vec3f(0.)),vec3f(1./2.4))-0.055,x*12.92,x<=vec3f(0.0031308));
}
@compute @workgroup_size(128)
fn main(@builtin(global_invocation_id) gid:vec3u) {
    let i=gid.x;
    if(i>=cfg.z){return;}
    let stage=cfg.w;
    let a=source[i].a;
    let b=source[i].b;
    let c=source[i].c;
    let d=source[i].d;
    if(stage==0u){
        var p=vec4f(0.);
        for(var k=0u;k<4u;k++){p+=(palette[u32(b[k])]*a)*c[k];}
        dest[i]=p;
        return;
    }
    if(stage==1u){
        let x=vec3f(a.x,b.x,c.x);
        let y=vec3f(a.y,b.y,c.y);
        let z=vec3f(a.z,b.z,c.z);
        let w=vec3f(a.w,b.w,c.w);
        let discard_tri=all(z<=vec3f(0.)) || all(x < -w) || all(x>w) || all(y < -w) || all(y>w);
        dest[i]=vec4f(select(1.,0.,discard_tri),0.,0.,1.);
        return;
    }
    let f0=mix(vec3f(0.04),a.xyz,a.w);
    let alpha=max(c.w*c.w,0.003);
    if(stage==2u){dest[i]=vec4f(f0,alpha);return;}
    var shadow=1.;
    if(stage==4u || stage==7u){shadow=ao(i,b.w);}
    if(stage==4u){dest[i]=vec4f(vec3f(shadow),1.);return;}
    let key=normalize(vec3f(-0.4,-0.6,0.7));
    let sky=vec3f(0.14,0.22,0.32)*(0.7+0.25*c.z);
    var light=sky;
    if(b.w>=-1.e18){
        let v=c.xyz;
        let n=b.xyz;
        let h=select(n,normalize(v+key),dot(v+key,v+key)>1.e-20);
        let nl=max(dot(n,key),0.);
        let nh=clamp(dot(n,h),0.,1.);
        let q=1.+(alpha*alpha-1.)*nh*nh;
        let ggx=alpha*alpha/max(3.14159265*q*q,1.e-8);
        let spec=mix(f0,vec3f(1.),pow(1.-clamp(dot(v,h),0.,1.),5.))*ggx;
        light=(a.xyz*(1.-a.w)*(0.18+0.64*nl)+spec*(0.12*nl))*shadow+d.xyz;
    }
    if(stage==3u){dest[i]=vec4f(light,1.);return;}
    let blend=mix(sky,light,d.w);
    if(stage==5u){dest[i]=vec4f(blend,1.);return;}
    dest[i]=vec4f(tonemap(blend),1.);
}
