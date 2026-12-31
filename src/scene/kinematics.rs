//! Command adapter for rig and motion tools.
use super::*;

pub(super) const HELP: &str = "controller joint parent x y z
jointframe joint y_axis up_axis roll_deg [originX,Y,Z]
jointaxes joint
jointlimit joint minX,Y,Z maxX,Y,Z | off
rigmirror first find replace x|y|z [new_parent]
rigtemplate name first
rigstamp template parent prefix originX,Y,Z [scale]
rigexport deform|minimal
iksolve clip first end target pole [space=world|parent|joint] [blend=1] [fps=60] [error=mm] [flips=count]
ikcheck clip first end target [space=world|parent|joint] [fps=60] [error=mm] [flips=count]
splineik clip first end guide... [space=world|parent|joint] [fps=60] [blend=1] [error=mm] [flips=count]
aimjoint clip joint local_axis target [space=world|parent|joint] [blend=1] [fps=60]
copyrot clip joint source [space=world|local|parent|joint] [blend=1] [fps=60]
twistjoint clip joint source local_axis fraction [blend=1] [fps=60]
secondary clip joint hz damping [tip=child] [fps=120] [preroll=8] [seed=0] [noise=m] [floor=z] [radius=m] [sphere=joint,r] [max=m] [tolerance=.01]
retarget source new src=dest... [space=local|world] [twist=src,axis,fraction] [lock=src,pole] [follow=src] [fps=60] [error=mm] [drift=mm]
retargetcheck source candidate src=dest... [space=local|world] [twist=src,axis,fraction] [lock=src,pole] [follow=src] [fps=60] [error=mm] [drift=mm]
solveinfo clip
marker clip id second
unmarker clip id
markers clip
posekeep id clip second [joint...]
poseapply id clip second [blend=1]
poselist
curvekey clip joint start end ease|in|out|hermite [out_tangent in_tangent] [fps=60]
retime clip new start end duration_factor [arc=joint] [fps=60]
actionlayer base layer new add|mix blend [joints=a,b] [fps=60]
breathe clip joint cycles rx,ry,rz dx,dy,dz [fps=60]
swing clip joint[,joint..] rx,ry,rz [dx,dy,dz] [cycles=1] [phase=0] [lag=.1] [grow=1] [mirror=x|x,.5] [stroke=.5] (one line swings a whole chain, each joint lag of a cycle later, and its other side; adds to what is there. Swim, flap, tail, breath, sway)
pulse clip joint[,joint..] rx,ry,rz [dx,dy,dz] at=s,s.. [dur=.2] [hold=0] [lag=0] [mirror=x] (out and back: blink, glance, nod, ear flick)
geoskin object radius joint=region... [barrier=region] [mask=region]
weightedit object normalize|prune min_weight|smooth passes amount [mask=region] [barrier=region]
weightbrush object joint worldX,Y,Z radius strength [mask=region]
weighttransfer source target [mirror=x|y|z] [map=source,dest] [limit=mm] [mask=region]
skinmode object dual|linear|clear
corrective region joint axis start_deg end_deg dx,dy,dz
skinbake object helper_prefix [fps=60] [error=.1] [quant=steps]
deformcheck object clip [fps=120] [error=mm]
skincheck S
wheel clip spindle radius_m [axis=x] [error=.1] [extent=m] [slip=0] [lift=t0,t1] [drive=t0,t1,degrees] [phase=0]
wheelcheck clip [spindle]
strainsweep clip [fps=24] [target=S] [fold=S] [stretch=%] [compression=%] [flips=count] [volume=%] [contact=A,B] [gap=mm] [penetration=mm]
loopcheck clip [fps=60] [linear=mm/s] [angular=deg/s] [pose=mm] [angle=deg] [accel=m/s2] [alpha=deg/s2] [tip=joint,x,y,z]";

pub(super) fn query(s: &Scene, f: &[&str]) -> Res<Option<String>> {
    if let ["deformcheck", id, name, opts @ ..] = f {
        return s
            .rig
            .deform_check(id, &s.get(id)?.draw(s), name, opts)
            .map(Some);
    }
    if let ["skincheck", selector] = f {
        return s.rig.skin_check(&s.selected(selector)?).map(Some);
    }
    if let ["strainsweep", name, opts @ ..] = f {
        return s.rig.strain_sweep(&s.draws(), name, opts).map(Some);
    }
    s.rig.kinetics_query(f)
}
pub(super) fn edit(s: &mut Scene, f: &[&str], _dir: &Path) -> Res<bool> {
    match f {
        ["skinbake", id, prefix, opts @ ..] => {
            let mut draws = vec![(id.to_string(), s.get(id)?.draw(s))];
            for other in s.rig.baked_deform_ids() {
                if other != *id
                    && let Ok(o) = s.get(&other)
                {
                    draws.push((other, o.draw(s)));
                }
            }
            s.rig.skin_bake(id, &draws, prefix, opts)?;
        }
        ["corrective", region, args @ ..] => {
            let r = s.region(region)?.clone();
            let d = s.get(&r.object)?.draw(s);
            s.rig.corrective(&r, &d, args)?;
        }
        [
            op @ ("geoskin" | "weightedit" | "weightbrush"),
            id,
            args @ ..,
        ] => {
            let d = s.get(id)?.draw(s);
            s.rig.edit_weights(id, &d, &s.regions, op, args)?;
        }
        ["weighttransfer", source, id, args @ ..] => {
            let a = s.get(source)?.draw(s);
            let b = s.get(id)?.draw(s);
            s.rig
                .transfer_weights((source, &a), (id, &b), &s.regions, args)?;
        }
        _ => return s.rig.kinetics_edit(f),
    }
    Ok(true)
}
