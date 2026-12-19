"""Offline visual and numeric Switch edits with a local Qwen2-VL checkpoint."""
import argparse
import asyncio
from io import BytesIO
import json
import os
from pathlib import Path
import re
import statistics
import sys
from time import perf_counter_ns

# No remote code, hosted inference, network fetches or file paths from the model.
os.environ.update(HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1", HF_HUB_DISABLE_TELEMETRY="1",
                  TOKENIZERS_PARALLELISM="false")
sys.path.insert(0, str(Path(__file__).resolve().parent))
from stdio import check, disposable, fixture, jolt, packet, save  # noqa: E402

STOPS = {"LEFT": "-0.024", "RIGHT": "0.024"}
FRAME = [0, 78]
MODES = ("preview", "both", "inspect")


def elapsed(start):
    return (perf_counter_ns() - start) / 1e6


def position(body):
    item = re.search(r"\bslider :signal \d+ tris @\[(-?[\d.]+), 0\.0, 0\.057\]", body)
    check(item and item[1] in STOPS.values(), "unexpected slider or off-track position")
    return item[1]


def select(model, processor, image, x):
    import torch
    from PIL import Image
    begin = perf_counter_ns()
    instruction = ("Move the red slider to the opposite end of its horizontal track. "
                   "The two stops are LEFT (X = -0.024 m) and RIGHT (X = +0.024 m).")
    if x is not None:
        instruction += f" The slider is currently at X = {x} m."
    instruction += " Reply with only the destination, LEFT or RIGHT."
    content = [{"type": "image"}] if image else []
    content.append({"type": "text", "text": instruction})
    prompt = processor.apply_chat_template([{"role": "user", "content": content}],
                                           tokenize=False, add_generation_prompt=True)
    images = [Image.open(BytesIO(image)).convert("RGB")] if image else None
    inputs = processor(text=[prompt], images=images, return_tensors="pt")
    inference = perf_counter_ns()
    with torch.inference_mode():
        ids = model.generate(**inputs, do_sample=False, max_new_tokens=10, use_cache=True)
    generation_ms = elapsed(inference)
    size = inputs.input_ids.shape[-1]
    image_tokens = int((inputs.input_ids == model.config.image_token_id).sum())
    answer = ids[0, size:]
    choice = processor.decode(answer, skip_special_tokens=True).strip().upper()
    return choice, dict(input_tokens=size, image_tokens=image_tokens, output_tokens=len(answer),
                        generation_ms=generation_ms, model_ms=elapsed(begin))


async def run(args):
    if args.out.exists():
        raise FileExistsError(args.out)
    start = perf_counter_ns()
    import torch
    import transformers
    from transformers import AutoProcessor, Qwen2VLForConditionalGeneration
    torch.set_num_threads(4)
    torch.set_num_interop_threads(1)
    weights = args.weights.resolve(strict=True)
    processor = AutoProcessor.from_pretrained(weights, local_files_only=True, use_fast=True, max_pixels=320 * 256,
                                               trust_remote_code=False)
    model = Qwen2VLForConditionalGeneration.from_pretrained(
        weights, dtype=torch.bfloat16, local_files_only=True, use_safetensors=True,
        trust_remote_code=False).eval()
    load_ms = elapsed(start)
    engine = args.binary.resolve(strict=True)
    output = dict(model="Qwen2VLForConditionalGeneration", transformers=transformers.__version__,
                  torch=torch.__version__, threads=4, model_setup_ms=load_ms, setup=[], attempts=[])
    for n, start_at in enumerate(STOPS):
        source = fixture("switch", 400)
        part = source["parts"]["slider"]
        part["at"] = [float(STOPS[start_at]), *part["at"][1:]]
        began = perf_counter_ns()
        async with disposable(engine) as (path, request, server, session):
            tools = (await session.list_tools()).tools
            schema = json.dumps([t.model_dump(exclude_none=True) for t in tools],
                                ensure_ascii=False, sort_keys=True, separators=(",", ":"))
            setup = server.instructions + "\n" + schema
            output["setup"].append(dict(start=start_at, initialize_ms=elapsed(began),
                                        schema_bytes=len(schema.encode()), setup_bytes=len(setup.encode()),
                                        setup_tokens=len(processor.tokenizer.encode(setup, add_special_tokens=False))))
            _, rev, _, _ = await request("start " + packet(jolt(source)[0]))
            original = path.read_bytes()
            for i in range(args.repeats):
                for j in range(len(MODES)):
                    mode = MODES[(n+i+j) % len(MODES)]
                    begin = perf_counter_ns()
                    visual = mode != "inspect"
                    elapsed_ms, now, body, image = await request(
                        "stats" if mode == "preview" else "inspect slider", rev=rev,
                        **({"preview": FRAME} if visual else {}))
                    check(now == rev, "scene changed during inspection")
                    x = None if mode == "preview" else position(body)
                    choice, row = select(model, processor, image, x)
                    row.update(start=start_at, mode=mode, choice=choice if choice in STOPS else "invalid",
                               accepted=False, tool_ms=elapsed_ms, round_trips=1, retries=0,
                               input_png_bytes=len(image or b""))
                    # Only one of two literal numeric commands can be attempted.
                    # Unknown, unparseable or unchanged targets never touch the journal.
                    if choice in STOPS and choice != start_at:
                        change = f"at slider {STOPS[choice]} 0 0.057;require 100000"
                        elapsed_ms, base, text, frame = await request(
                            "trial " + change, rev=rev, preview=FRAME)
                        token = re.search(r" accept ([0-9a-f]+)\b", text)
                        check(token and base == rev and original == path.read_bytes(), "unsafe trial")
                        row["tool_ms"] += elapsed_ms
                        row["first_trial_ms"] = elapsed(begin)
                        elapsed_ms, edited, _, saved = await request(
                            "accept " + token[1], rev=rev, preview=FRAME)
                        check(frame == saved and rev != edited and (not visual or frame != image),
                              "commit differs from trial")
                        row["tool_ms"] += elapsed_ms
                        elapsed_ms, current, result, _ = await request("inspect slider", rev=edited)
                        check(current == edited and position(result) == STOPS[choice], "incorrect edit")
                        row["tool_ms"] += elapsed_ms
                        row.update(round_trips=4, accepted=True, output_png_bytes=len(saved))
                    row["wall_ms"] = elapsed(begin)
                    if row["accepted"]:
                        _, restored, _, _ = await request("undo", rev=edited)
                        check(restored == rev, "undo revision")
                    check(original == path.read_bytes(), "undo lost original source")
                    output["attempts"].append(row)
                    print(start_at, mode, row["choice"], row["accepted"], row["wall_ms"], flush=True)
    output["summary"] = {}
    for mode in MODES:
        rows = [r for r in output["attempts"] if r["mode"] == mode]
        accepted = [r for r in rows if r["accepted"]]
        output["summary"][mode] = dict(
            attempts=len(rows), accepted=len(accepted),
            accepted_median_ms=statistics.median(r["wall_ms"] for r in accepted) if accepted else None,
            median_model_ms=statistics.median(r["model_ms"] for r in rows),
            **{k: sum(r[k] for r in rows) for k in
               ("input_tokens", "image_tokens", "output_tokens", "round_trips", "retries")})
    save(args.out, output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("binary", "weights", "out"):
        parser.add_argument(field, type=Path)
    parser.add_argument("--repeats", type=int, choices=range(1, 11), default=3, metavar="1..10")
    asyncio.run(run(parser.parse_args()))
