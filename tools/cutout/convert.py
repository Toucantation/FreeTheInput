#!/usr/bin/env python3
"""Turns the U2-Net-p model into src-tauri/cutout/data/cutout.bin, which src-tauri/cutout runs.

U2-Net-p finds the main thing in a photo (https://github.com/xuebinqin/U-2-Net,
Xuebin Qin and others, Apache License 2.0). This takes the ONNX copy from
https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2netp.onnx,
keeps only the steps that lead to its first output, for a 320 x 320 picture,
and stores the numbers as 16-bit floats.

    pip install onnx onnxruntime numpy
    python3 tools/cutout/convert.py u2netp.onnx src-tauri/cutout/data/cutout.bin

The file: "FTICUT1\\0"; u32 steps; each step u8 kind, u16 out, u8 inputs, u16
per input, then conv: u16 out channels, u8 kernel, u8 dilation, u32 weights at,
u32 bias at (counted in numbers); resize: u16 height, u16 width. Then u32
numbers, and the numbers. Little-endian. Tensor 0 is the picture.
"""
import struct
import sys

import numpy as np
import onnx
import onnxruntime as ort
from onnx import numpy_helper

CONV, RELU, POOL, RESIZE, CONCAT, ADD, SIGMOID = range(7)
KIND = {"Conv": CONV, "Relu": RELU, "MaxPool": POOL, "Resize": RESIZE, "Concat": CONCAT, "Add": ADD, "Sigmoid": SIGMOID}


def main(src, dst):
    model = onnx.load(src)
    g = model.graph
    init = {i.name: numpy_helper.to_array(i) for i in g.initializer}
    made = {o: n for n in g.node for o in n.output}
    want = g.output[0].name

    # The sizes things are resized to, from a run at 320 x 320.
    probe = onnx.load(src)
    resized = [n.output[0] for n in g.node if n.op_type == "Resize"]
    del probe.graph.output[:]
    probe.graph.output.extend(onnx.helper.make_empty_tensor_value_info(r) for r in resized)
    s = ort.InferenceSession(probe.SerializeToString(), providers=["CPUExecutionProvider"])
    out = s.run(None, {s.get_inputs()[0].name: np.zeros((1, 3, 320, 320), np.float32)})
    size = {n: o.shape[2:] for n, o in zip(resized, out)}

    needed, todo = set(), [want]
    while todo:
        n = made.get(todo.pop())
        if n is None or id(n) in needed or n.op_type not in KIND:
            continue
        needed.add(id(n))
        todo += [n.input[0]] if n.op_type in ("Conv", "Resize") else list(n.input)

    ids, steps, numbers, at = {s.get_inputs()[0].name: 0}, b"", [], 0
    count = 0
    for n in g.node:
        if id(n) not in needed:
            continue
        inputs = [n.input[0]] if n.op_type in ("Conv", "Resize") else list(n.input)
        ids[n.output[0]] = len(ids)
        steps += struct.pack("<BHB", KIND[n.op_type], ids[n.output[0]], len(inputs))
        steps += b"".join(struct.pack("<H", ids[i]) for i in inputs)
        if n.op_type == "Conv":
            a = {x.name: onnx.helper.get_attribute_value(x) for x in n.attribute}
            w, b = init[n.input[1]], init[n.input[2]]
            k, d = w.shape[2], a["dilations"][0]
            assert a["group"] == 1 and set(a["strides"]) == {1} and k in (1, 3) and set(a["pads"]) == {d * (k // 2)}
            steps += struct.pack("<HBBII", w.shape[0], k, d, at, at + w.size)
            numbers += [w.ravel(), b.ravel()]
            at += w.size + b.size
        elif n.op_type == "Resize":
            steps += struct.pack("<HH", *size[n.output[0]])
        count += 1
    data = np.concatenate(numbers).astype("<f2")
    with open(dst, "wb") as f:
        f.write(b"FTICUT1\0" + struct.pack("<I", count) + steps + struct.pack("<I", len(data)) + data.tobytes())
    print(f"{count} steps, {len(data)} numbers")


main(*sys.argv[1:])
