# Motion authoring and checks

Use these commands after defining a skeleton. They replay in ordinary projects and trials. Geometry, distance and point offsets use meters. Rotations use degrees and time uses seconds. Error limits labeled `mm` use millimeters. A solver writes editable keys when the command runs. When a driving track changes, run its dependent bake again. A failed tolerance check aborts the batch.

## Rolling wheels

Put steering and suspension on a parent, the rotating rim and rotor on a child, and the caliper on the parent. This example starts on an empty scene. At 1 s the wheel has turned twice. It stops for 0.25 s, reverses once, and steers while stationary.

```text
joint Root - 0 0 0
joint Mount Root .83 -1.534 .3875
joint Spin Mount .83 -1.534 .3875
cylinder Rim .3875 .14 48 @.83,-1.534,.3875 ^0,90,0
cylinder Rotor .18 .02 32 @.92,-1.534,.3875 ^0,90,0
box Caliper .08 .1 .08 @.92,-1.534,.56
bind Rim Spin
bind Rotor Spin
bind Caliper Mount
clip Drive 3 once
track Drive Root 0,0,0,0 1,0,0,0,0,-4.869468613,0 1.25,0,0,0,0,-4.869468613,0 2.25,0,0,0,0,-2.434734306,0
track Drive Mount 0,0,0,0 2.5,0,0,0 3,0,0,15
wheel Drive Spin .3875 axis=x error=.1
wheelcheck Drive
skincheck *
```

`wheel CLIP SPINDLE RADIUS` integrates the velocity of **each hub** projected onto its rolling direction. The direction is the normalized cross product of its oriented axle with world +Z. Signed angular advance equals projected travel divided by effective radius. A 0.3875 m wheel rolls 2.4347343065 m per revolution. A turn changes the velocities of offset hubs, so each spindle needs its own command. Mirrored axles reverse both the projection sign and the axis. A vertical axle has no rolling direction.

- `axis=x` selects the local axle. Axis arguments accept `x`, `-x`, `y`, `-y`, `z`, `-z` or a nonzero comma-separated vector.
- `phase=0` sets the starting angle. `slip=0` gives rolling without slip. The multiplier is one plus slip, in the range 0–101. `slip=-1` locks the spindle.
- `lift=t0,t1` suspends travel-driven spin over an interval. `drive=t0,t1,degrees` adds uniform angular travel, including on a lifted spindle. Repeat either option as needed. For a 90° diagnostic spin at rest use `drive=2.25,2.5,90`.
- `error=.1` is the target position tolerance in mm at the rolling radius. Set `extent=m` to the farthest relevant distance from the axle when larger. Adaptive time subdivision resolves velocity changes, holds, reversals and complete turns. The GLB writer also subdivides coarse parent rotations for importers that normalize linearly interpolated quaternion components. Very tight limits, vertical axles or exhausted key precision fail.
- `wheelcheck CLIP [SPINDLE]` reintegrates the motion and compares the baked keys. It reports projected travel, signed turns, key count, maximum angular step and an estimate of spindle interpolation error. GLB export repeats this check. Changing the vehicle motion can make a wheel bake stale. Reissue `wheel` with the desired settings. A spindle must start unkeyed or have an earlier wheel bake. Apply action layering and retiming before baking wheels.

This is a kinematic rolling model. Slip, lift and powered motion are inputs. The position estimate covers the specified lever arm during angular interpolation. Floating-point losses in very large scenes and resampling by external importers need separate target checks.

## Loop and deformation checks

`loopcheck CLIP [fps=60] [linear=mm/s] [angular=deg/s] [pose=mm] [angle=deg] [accel=m/s²] [alpha=deg/s²] [tip=joint,x,y,z]` compares true terminal and initial poses. It computes one-sided world velocities analytically from the first and last key intervals, accumulating the parent’s angular velocity at each pivot. Root translation over the cycle is recorded and subtracted from the pose error. Changes in root speed still count. The optional tip is a meter offset in joint-local axes. Read its velocities before and after the wrap to catch a discontinuity at a feather or fingertip.

The acceleration report samples the frame grid and authored key times. It measures change in velocity over elapsed time and treats an instantaneous slope discontinuity as a jump over one frame. Each peak names the joint and frame. Supply only the thresholds to enforce. For example `loopcheck Hover fps=60 angular=5 linear=20 tip=Wing,1,0,0` can reject matching endpoint poses with opposite velocities.

`strainsweep CLIP [fps=24] [target=S] [fold=S] [stretch=%] [compression=%] [flips=count] [volume=%] [contact=A,B] [gap=mm] [penetration=mm]` reviews bound geometry at every sampled frame and authored key, including the true last pose. The following measurements appear in the report.

- The report gives the peak and approximate 95th percentile of extension and shortening of unique geometric edges relative to rest. Every edge contributes to both distributions, with zero for the inactive direction. Percentiles use 0.01 percentage point buckets through 100% and logarithmic buckets above that. Tolerances compare full values.
- Peak locations identify the worst object, edge indices and time. A declared `fold=S` exempts only the matching objects from the compression limit. Their measured peak stays visible. Stretch, flip and volume checks still apply.
- The flip total counts collapsed or reversed triangles relative to transported rest normals. `flips` limits each frame. `volume` limits absolute percentage change of signed enclosed volume on each closed object. A volume threshold requires a measurable rest volume.
- With `contact=A,B`, the engine probes both surfaces, including crossing edge intervals. The gap uses vertex-to-triangle and edge-to-edge distances. Penetration is estimated from interior samples on the two surfaces and an overlap probe. Supply closed, non-self-intersecting solids. Use `gap` to keep an attachment together and `penetration` to limit intersections. A contact sample is a crossing or a separation under 0.001 mm. Very narrow contacts or peaks between samples can be missed.
- With any limit, the engine rejects the batch at the first failing sample and reports its frame. At most 250 million combined face and vertex samples and 32 million contact-tree visits are allowed per query. Narrow `target` or the contact pair for expensive scenes.

For a local correction try `trial weightedit Wing smooth 2 .25 mask=Elbow;strainsweep Fly target=Wing fps=48 compression=15`. Keep the change only after checking the other motions.

## Local axes, control trees and export skeletons

`jointframe JOINT Y_AXIS UP_AXIS ROLL [X,Y,Z]` aligns local +Y to a world direction and uses the projected up direction for +Z. Roll is about the new local +Y. The optional vector edits the world rest pivot, keeping the root at zero. Mesh rest positions remain fixed. The child’s own rest frame stays in world coordinates. Existing local keys follow the edited frame. `jointaxes JOINT` reports world axes, role, limits and pivot.

`rigmirror FIRST FIND REPLACE x|y|z [PARENT]` duplicates a complete subtree across the named world plane through the origin. It replaces the first matching fragment of every name and reflects rest orientations and limits. The default parent is the original parent. For example `rigmirror Wing.L .L .R x` needs the fragment `.L` on every copied bone. Bind opposite-side meshes explicitly. `rigtemplate ID FIRST` captures a reusable subtree. `rigstamp ID PARENT PREFIX X,Y,Z [SCALE=1]` instantiates it at the supplied pivot. Templates capture the skeleton and limits. Bindings and animation tracks stay separate.

`controller ID PARENT X Y Z` adds a control at a world rest point. Key controls like ordinary joints. A control may parent other controls, never a deform joint. Skin weighting excludes controls. Bake their effect onto the deform hierarchy before export. `rigexport deform` exports all deform bones by default. `rigexport minimal` additionally omits unused branches, retaining weighted bones and their ancestors. Neither export changes the editable skeleton.

`jointlimit ID minX,Y,Z maxX,Y,Z` sets bounds in local XYZ Euler degrees within ±180°. Setting limits checks existing keys. Authored out-of-range keys fail. IK and retargeting clamp rotations before reporting residuals. Use `jointlimit ID off` to clear limits. These are key-space limits. Euler angles can be ambiguous near gimbal lock.

For explicitly oriented rigs the GLB encodes the up-axis change on the root so local axes round-trip. In Blender choose the **Blender** bone heuristic for this test. Other heuristics can reorient bones. Ordinary rigs without `jointframe` retain the previous GLB convention.

## Constraints, contacts and retargeting

This empty-scene example drives a two-bone chain with a moving wrist control and an elbow pole.

```text
joint Root - 0 0 0
joint Arm Root 0 0 0
joint Elbow Arm 1 0 0
joint Wrist Elbow 2 0 0
controller Goal Root 1.5 0 0
controller Pole Root 0 0 1
box Cuff .1 .1 .1 @2,0,0
bind Cuff Wrist
clip Reach 1
track Reach Goal 0,0,0,0 .5,0,0,0,0,.6,0 1,0,0,0
iksolve Reach Arm Wrist Goal Pole fps=60 error=.1 flips=0
ikcheck Reach Arm Wrist Goal fps=120
```

Goals and poles accept joint names for moving controls or literal `x,y,z` points. Named joints supply their sampled world pivots. For literal points `space=world` is the default, `space=parent` uses the first bone’s parent and `space=NAME` uses a named reference frame. Avoid targets inside the driven subtree. `blend=0..1` mixes the original FK rotation with the solved rotation. The default of 1 applies the full solution. Use `fps=60` or another integer 1–240. `solveinfo CLIP` shows the most recent solve report recorded for that clip. After later edits use the independent check again.

| Command | Effect |
|---|---|
| `iksolve CLIP FIRST END GOAL POLE` | Solve exactly two bones using the pole plane and segment lengths. Unreachable targets clamp to reach. A singular pole fails. Use a world point to plant a foot. |
| `splineik CLIP FIRST END GUIDE GUIDE ...` | Follow a Catmull–Rom path from the first joint through 2–64 guides, finding successive sphere intersections at the actual segment lengths. A short guide extends along its last direction. |
| `ikcheck CLIP FIRST END GOAL` | Re-evaluate endpoint distance and changes of bend-plane direction over the chain. A reversal greater than 90° between usable samples counts as a flip. The report counts samples outside the specified tolerance, or beyond 0.01 mm if no limit is enforced. `error=mm` and `flips=count` also work on the two IK bakes. |
| `aimjoint CLIP JOINT LOCAL_AXIS GOAL` | Swing the authored local axis onto a target direction. |
| `copyrot CLIP JOINT SOURCE` | Match the source world orientation. `space=local` copies keyed rotations. `space=parent` or a named frame copies the source orientation measured in that frame into the driven local channel. |
| `twistjoint CLIP JOINT SOURCE AXIS FRACTION` | Extract and unwrap the source’s local twist component, then drive an existing helper joint by a fraction from −1 to 1. Use intermediate source keys for multiple turns. Bind the helper to the affected ring. |

`retarget SOURCE NEW src=dest ... [space=local|world] [twist=src,axis,fraction] [lock=src,pole] [follow=src] [fps=60] [error=mm] [drift=mm]` copies between distinct named skeleton branches in one document. It carries root motion and markers, scales translation by destination/source rest length and applies target limits. Local mode matches the authored axes. World mode converts rest-frame orientation and parent offsets. Repeat `twist` or `lock` on different mapped sources. A lock solves the last two destination bones against the original world point. Use independent chains with two movable bones below the root. The pole may be a joint or a three-component point.

A contact constraint can rotate a shared parent and carry nearby limbs away from the source. Use one `follow=SourceTip` per independent neighboring branch to aim its mapped parent at the original tip after solving the locks. The target moves on the bone’s fixed-length sphere, subject to local limits. It may still miss. A follow parent must have a mapping and cannot be an ancestor of another endpoint. `drift=mm` rejects any mapped joint beyond that displacement, including an intentional change of proportions. The check samples keys and up to 240 Hz. Leave it out for diagnosis first.

`retargetcheck SOURCE CANDIDATE src=dest ...` takes the same mapping and options. It reports the peak contact error, segment stretch against destination rest, angular deviation and world displacement, each with its joint and time. The check includes the keys and twice the requested sample rate up to 240 fps. A lock outside `error` rejects the bake. For example `retarget Reach Wide Arm=Upper2 Elbow=Lower2 Wrist=Tip2 lock=Wrist,Pole error=.2` assumes the destination joints already exist. Review the displacement on unlocked siblings before accepting a lock that turns a shared parent.

## Keep weights on the intended limb

Start with `skin` on the destination. Use an existing named `region` to identify a seed loop, mask or barrier. Corrections persist as local-position pins across split normals and UVs. A mask limits the points that change. A barrier keeps its previous weights and prevents propagation through it. With body parts touching, put a seed on each component and avoid shared points between unrelated surfaces.

```text
joint Root - 0 0 0
joint Chest Root 0 0 1
joint Claw.L Root 1 0 1
joint Claw.R Root -1 0 1
taper Wing.L 0,1,1 1,1,1 2,1,1 @1,0,0
mirror Wing.L Wing.R x
skin Wing.* .3
region Shoulder Wing.L z min
region Elbow Wing.L z 1
region Nail Wing.L z max
pin Elbow Claw.L=1
geoskin Wing.L .3 Chest=Shoulder Claw.L=Nail barrier=Elbow
weightedit Wing.L smooth 3 .7 barrier=Elbow
weighttransfer Wing.L Wing.R mirror=x map=Claw.L,Claw.R limit=.01
weights Nail
skincheck Wing.*
```

- `geoskin OBJECT RADIUS JOINT=REGION ... [barrier=REGION] [mask=REGION]` computes shortest distances along mesh edges in world meters. Coincident render corners share a geometric vertex. Joint candidates fall off with a Gaussian of the geodesic distance. Seed points stay assigned to their own zero-distance sources. Supply a seed for every affected component after removing the barrier loops. Unreachable points fail by vertex index. Use up to 8 million point-source pairs.
- `weightedit OBJECT normalize`, `weightedit OBJECT prune MIN_WEIGHT` and `weightedit OBJECT smooth PASSES AMOUNT` support `mask=REGION`. Smooth also accepts `barrier=REGION`. Smoothing mixes each point with its one-ring mean over 1–128 simultaneous passes using an amount from 0 to 1. Prune rejects zero totals. The four strongest influences are retained and normalized.
- `weightbrush OBJECT JOINT X,Y,Z RADIUS STRENGTH [mask=REGION]` uses a world-space spherical brush with smooth radial falloff. Strength from 0 to 1 blends toward the named joint. Negative values down to −1 reduce its influence.
- `weighttransfer SOURCE TARGET [mirror=x|y|z] [map=A,B] [limit=mm] [mask=REGION]` uses nearest world-space source points, optionally reflected through a world plane at zero. Repeat `map` to replace more joint names. The limit is a positive maximum correspondence distance. Verify the destination with `weights REGION` and `skincheck S`.
- `skincheck S` requires every selected mesh to be bound. It validates rest triangles, influence indices, normalization, finiteness and the four-slot representation. GLB export also validates smooth skin assignments. Reject implausible influence names before approving a pose.

## Twist volume and portable skins

`skinmode OBJECT dual` evaluates normalized dual-quaternion blends on a smooth skin. `skinmode OBJECT linear` restores linear evaluation and keeps corrective layers. `skinmode OBJECT clear` removes both. Use a twist helper when a large relative angle would cross the shortest-arc boundary.

`corrective REGION JOINT AXIS START END DX,DY,DZ` adds a regional displacement in the driver's rest-world basis. The local twist angle activates the displacement between signed thresholds, using a smooth ramp. Both thresholds must be on the same side of zero, with END farther from zero within ±180°. Corrections sum, up to 32 per skin. Author corrections after geometry edits.

```text
box Sleeve .2 .2 1
joint Root - 0 0 0
joint Neck Root 0 0 0
joint Wrist Root 0 0 0
skin Sleeve .5 Neck Wrist
region upper Sleeve z max
clip Twist 1
track Twist Wrist 0,0,0,0 1,0,0,160
skinmode Sleeve dual
corrective upper Wrist z 30 120 0,0,.04
deformcheck Sleeve Twist
skinbake Sleeve Aux fps=120 error=.1
deformcheck Sleeve Twist fps=240 error=.1
```

`deformcheck OBJECT CLIP [fps=120] [error=mm]` compares every posed point against the ordinary linear skin before baking and against the portable helper skin afterwards. It reports peak and RMS error and the largest volume difference relative to enclosed rest volume.

`skinbake OBJECT PREFIX [fps=60] [error=.1] [quant=STEPS]` checks all existing clips and records a recipe for GLB and Studio. Each export rebuilds the selected animations and validates the result against the reference poses at twice the bake rate and all keys. The editable rig keeps its original bones. A temporary export skeleton assigns a rigid helper per distinct dual-quaternion weight group and corrective mask. For ordinary linear skin with corrections only, helper channels carry each affected bone plus the displacement. A rig may use at most 256 joints including helpers. Set `quant=16` to group similar dual weights into rounded steps if necessary. Quantization still has to pass the measured tolerance. Tight tolerances, missing corrective regions, excessive key counts and exhausted helper budgets fail. A dual or corrective skin needs an explicit bake before export. Run `skinbake` again after changing skin mode or adding corrections.

## Timing, actions and events

| Command | Effect |
|---|---|
| `marker CLIP ID SECOND`, `unmarker CLIP ID`, `markers CLIP` | Set, remove or list named events. Up to 256 per clip. Reduced clips retain event times and protect the neighboring keys. GLB animation `extras.markers` maps names to seconds. Event playback depends on the importer. |
| `posekeep ID CLIP SECOND [JOINT...]`, `poseapply ID CLIP SECOND [BLEND=1]`, `poselist` | Capture selected local poses or all joints, then insert a weighted pose at a new time. Keep up to 128 reusable poses. |
| `curvekey CLIP JOINT START END ease|in|out [FPS=60]` | Replace an interval on an existing track with sampled cubic easing. The endpoint poses are retained. |
| `curvekey CLIP JOINT START END hermite OUT IN [FPS=60]` | Supply tangents as `angularX,Y,Z/linearX,Y,Z` in degrees per second and meters per second. Angular tangents operate on the relative rotation vector. |
| `retime CLIP NEW START END FACTOR [arc=JOINT] [fps=60]` | Scale the interval duration, preserve earlier motion and shift the following keys. Markers use the same time mapping. With `arc`, redistribute timing by distance traveled by the named joint. A 0.1% uniform-time contribution keeps the map monotone over holds. |
| `actionlayer BASE LAYER NEW add|mix BLEND [joints=A,B] [fps=60]` | Combine matching-duration clips with the same loop mode. Add applies weighted local deltas. Mix interpolates toward the layer. A conflicting marker time fails. |
| `swing CLIP JOINT[,JOINT..] RX,RY,RZ [DX,DY,DZ] [cycles=1] [phase=0] [lag=.1] [grow=1] [mirror=x] [stroke=.5]` | Add one smooth swing to a whole chain, each joint a little later than the one before, and to the joints on its other side. `mirror=x,.5` moves the other side half a cycle later, as in a walk. `stroke=.35` makes the way down quicker than the way back, as in a swim or a wing beat. |
| `pulse CLIP JOINT[,JOINT..] RX,RY,RZ [DX,DY,DZ] at=S,S.. [dur=.2] [hold=0] [lag=0] [mirror=x]` | Add a move out and back at given seconds: a blink, a glance with `hold=.8`, an ear flick. |
| `breathe CLIP JOINT CYCLES RX,RY,RZ DX,DY,DZ [FPS=60]` | Add a periodic sinusoidal local rotation and translation to the sampled pose. Use integer cycles with at least eight samples per cycle. |

For a one-second stroke, `marker Fly plant .5;retime Fly Slow .5 1 2;reduce Slow Light;markers Light` keeps the plant at 0.5 s and doubles recovery time. Use `drift Slow Light 120` to inspect the reduction. Action operations and constraints write ordinary tracks, each with increasing time and finite poses. Generated clips are limited to 65,536 keys per clip and 1,048,576 keys across the rig. High sample counts can also exceed the joint-evaluation budget. Split long sequences or lower the sampling rate.

## Secondary motion

`secondary CLIP JOINT HZ DAMPING [tip=CHILD] [fps=120] [preroll=8] [seed=0] [noise=m] [floor=Z] [radius=m] [sphere=JOINT,R] [max=m] [tolerance=.01]` adds a damped spring to a child joint’s world position. With `tip`, it rotates the driven bone to follow a damped child endpoint at the original length. This works for controls on a tail, digit, cloth edge or mane. Bake parents before children.

The solver uses fixed steps and implicit integration. Keep at least four samples per spring cycle, with 8–240 steps per second requested and damping ratio above zero through 20. Seeded periodic forcing is optional. A floor and up to 16 independent spherical controls constrain a sampled point of the stated radius. `max` limits displacement from the original point. These are point constraints. Run a surface `strainsweep` on the attached meshes to review clearance.

Looping clips pre-roll up to the chosen number of periods, compensate root travel, check the periodic residual, and match the first and last one-sided local tangents. Collision checks include half-step samples on the baked keys. Unsettled, incompatible or penetrating results beyond `tolerance` in mm fail. Use `solveinfo` for the recorded residual and `loopcheck` for resulting world-space velocities. For example `secondary Hover Mane 2 .8 seed=17 noise=.01 floor=0 radius=.05 sphere=Body,.7` requires existing Mane and Body joints.

## Repeat the checks

`cargo test --locked --test kinematics` exercises ordinary command replay, failure rollback, marker preservation, skinning, IK, retargeting, secondary motion, wheel winding and GLB channel sampling. With Blender available and the local Showdown and ModelingAudit fixtures present, run `cargo test --locked --test kinematics -- --ignored --nocapture --test-threads=1`. The optional tests review a local dragon wing correction and retarget the hover to a longer neck and wider wings. They replace the Jeep’s externally generated spindle tracks in memory and evaluate every vertex at quarter-frame intervals on the original maneuver, a translating turn and a circular turn with steering and suspension. They also import mirrored rest frames and the portable corrective skin. Temporary GLBs are written under the build directory. Original projects remain unchanged.
