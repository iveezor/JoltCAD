// Validate original bytes, then independently import the self-contained exchange copy.
// Dependencies are installed explicitly by the operator, never resolved from the asset.
"use strict";
const fs = require("node:fs");
const path = require("node:path");
const [modules, extension] = process.argv.slice(2);
const validator = require(path.join(modules, "gltf-validator/index.js"));
const {NodeIO, Logger} = require(path.join(modules, "transform.cjs"));
if (validator.version() !== "2.0.0-dev.3.10") throw Error("Khronos validator version mismatch");

class Channel {
    constructor(n) {
        this.count = 0;
        this.min = Array(n).fill(Infinity);
        this.max = Array(n).fill(-Infinity);
        this.mean = Array(n).fill(0);
        this.squares = Array(n).fill(0);
        this.spatial = Array(n).fill(0);
    }
    add(values, p) {
        if (!values) return;
        ++this.count;
        const f = p[0] + p[1] * .5 + p[2] * .25;
        values.forEach((v, i) => {
            this.min[i] = Math.min(this.min[i], v);
            this.max[i] = Math.max(this.max[i], v);
            this.mean[i] += v;
            this.squares[i] += v*v;
            this.spatial[i] += v*f;
        });
    }
    result() {
        if (!this.count) return null;
        for (const key of ["mean", "squares", "spatial"])
            this[key] = this[key].map(x => x/this.count);
        return this;
    }
}
function point(m, v) {
    const [x,y,z] = v;
    return [0,2,1].map(i => (i === 2 ? -1 : 1) * (x*m[i]+y*m[i+4]+z*m[i+8]+m[i+12]));
}
function multiply(a, b) {
    const m = Array(16).fill(0);
    for (let col=0; col<4; ++col)
        for (let row=0; row<4; ++row)
            for (let k=0; k<4; ++k) m[4*col+row] += a[4*k+row] * b[4*col+k];
    return m;
}
function mesh(node, root) {
    const m = node.getWorldMatrix();
    const name = node.getName() || node.getMesh().getName() || "Node"+root.listNodes().indexOf(node);
    const positions = new Channel(3), normals = new Channel(3), uv = new Channel(2);
    const slots = new Map();
    const bones = node.getSkin()?.listJoints() || [];
    const joints = bones.map(j => j.getName() || "Node"+root.listNodes().indexOf(j));
    const inverse = node.getSkin()?.getInverseBindMatrices();
    const bind = bones.map((j,i) => inverse ? multiply(j.getWorldMatrix(),inverse.getElement(i,[]))
        : j.getWorldMatrix());
    const influences = Object.create(null);
    const weightMoments = Object.create(null);
    let maxInfluences = 0, weightError = 0, normalError = 0;
    for (const prim of node.getMesh().listPrimitives()) {
        const mat = prim.getMaterial();
        const attr = k => prim.getAttribute(k);
        const indices = prim.getIndices(), pos = attr("POSITION");
        const count = indices ? indices.getCount() : pos.getCount();
        const mode = prim.getMode();
        const triangles = mode === 4 ? count/3 : count-2;
        if (!slots.has(mat)) {
            const factors = mat ? [...mat.getBaseColorFactor(), mat.getMetallicFactor(),
                mat.getRoughnessFactor()] : [1,1,1,1,1,1];
            const maps = [mat?.getBaseColorTexture(), mat?.getMetallicRoughnessTexture(),
                mat?.getNormalTexture(), mat?.getOcclusionTexture(), mat?.getEmissiveTexture()].map(Boolean);
            slots.set(mat, {name: mat?.getName() || "", factors, maps, triangles: 0});
        }
        slots.get(mat).triangles += triangles;
        for (let t = 0; t < triangles; t++) {
            const corners = mode === 4 ? [3*t, 3*t+1, 3*t+2] :
                  mode === 5 ? [t, t+1, t+2] : [0, t+1, t+2];
            for (const corner of corners) {
                const v = indices ? indices.getScalar(corner) : corner;
                const value = k => attr(k)?.getElement(v, []);
                const local = pos.getElement(v, []);
                const p = joints.length ? [0,0,0] : point(m, local);
                if (joints.length) {
                    let sum = 0;
                    const boneWeights = new Map();
                    for (let k=0; attr("JOINTS_"+k); ++k) {
                        const ids = value("JOINTS_"+k);
                        value("WEIGHTS_"+k).forEach((w,j) => {
                            const joint = joints[ids[j]];
                            sum += w;
                            if (w > 0) {
                                const rest = point(bind[ids[j]],local);
                                for (let i=0; i<3; ++i) p[i] += w*rest[i];
                            }
                            if (w > 1e-7) boneWeights.set(joint, (boneWeights.get(joint)||0)+w);
                        });
                    }
                    if (!(sum > 0)) throw Error("Zero skin weight");
                    for (let i=0; i<3; ++i) p[i] /= sum;
                    maxInfluences = Math.max(maxInfluences, boneWeights.size);
                    weightError = Math.max(weightError, Math.abs(sum-1));
                    for (const [joint,w] of boneWeights) {
                        influences[joint] = (influences[joint] || 0)+w;
                        const moment = weightMoments[joint] ||= [0,0,0];
                        for (let i=0; i<3; i++) moment[i] += p[i]*w;
                    }
                }
                positions.add(p, p);
                uv.add(value("TEXCOORD_0"), p);
                const n = value("NORMAL");
                if (n) {
                    normals.add([n[0],-n[2],n[1]], p);
                    normalError = Math.max(normalError, Math.abs(Math.hypot(...n)-1));
                }
            }
        }
    }
    for (const key of Object.keys(influences)) {
        influences[key] /= positions.count;
        weightMoments[key] = weightMoments[key].map(x => x / positions.count);
    }
    return {name, slots: slots.size, joints: [...joints].sort(), triangles: positions.count / 3,
        positions: positions.result(), uv: uv.result(), normals: normals.result(),
        slotData: Array.from(slots.values()), influences, weightMoments, maxInfluences, weightError, normalError};
}

async function main() {
    const external = JSON.parse(fs.readFileSync("resources.json", "utf8"));
    const raw = new Uint8Array(fs.readFileSync("original."+extension));
    const report = await validator.validateBytes(raw, {uri: "original."+extension, maxIssues: 4096,
        externalResourceFunction: async uri => {
            if (!Object.hasOwn(external, uri) || !/^file[0-9]+$/.test(external[uri])) throw Error("URI denied");
            return new Uint8Array(fs.readFileSync(external[uri]));
        }});
    const {numErrors, numWarnings, numInfos, numHints, messages, truncated} = report.issues;
    const result = {version: validator.version(), numErrors, numWarnings, numInfos, numHints,
        messages: messages.filter(m => m.severity < 2), truncated};
    if (!numErrors) {
        const io = new NodeIO().setLogger(new Logger(Logger.Verbosity.SILENT));
        const doc = await io.readBinary(new Uint8Array(fs.readFileSync("snapshot.glb")));
        const root = doc.getRoot(), parts = [];
        const scene = root.getDefaultScene() || root.listScenes()[0];
        if (!scene) throw Error("Expected a glTF scene");
        scene.traverse(n => { if (n.getMesh()) parts.push(mesh(n, root)); });
        const clips = root.listAnimations().map((anim, index) => {
            const times = anim.listSamplers().map(s => s.getInput());
            return {name: anim.getName() || "Clip"+index,
                    start: Math.min(...times.map(t => t.getScalar(0))),
                    end: Math.max(...times.map(t => t.getScalar(t.getCount()-1)))};
        });
        result.independent = {version: "@gltf-transform/core@4.2.1", parts, clips};
    }
    fs.writeFileSync("independent.json", JSON.stringify(result), {flag: "wx"});
}
main().catch(err => {console.error(err.message); process.exitCode = 1;});
