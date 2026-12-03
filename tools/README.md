# tools

The model pipeline, in order. Run every script **from the repo root** - they
resolve `JB core img batch/` and `models/` relative to it. Every `.onnx` lives
in `models/`; nothing reads one from anywhere else.

| Script | Does |
|---|---|
| `1. run_inference_stages.py` | Dumps one image's four stages (normalised input, raw logits, sigmoid, thresholded) as jpgs. Reads the side from the model; `BIREFNET_ONNX` picks which one. |
| `2. export_onnx.py` | Exports `ZhengPeng7/BiRefNet_lite` from Hugging Face at a fixed square side. Opset 20, so deformable convs stay a single native `DeformConv`. |
| `3. quantize_int8.py` | Static int8 quantization, calibrated on the garment set. The settings in it are load-bearing and documented in its docstring. |
| `4. compare_models.py` | A/B any two exports: throughput under Pproni's real concurrency model, plus mask IoU against the first. |
| `5. remove_deformconv.py` | Turns a stock export into the file the exe embeds: `DeformConv` becomes `GridSample` + `Conv` (so a graphics card can run it), `Gelu` becomes plain maths (opset 19), and a Reshape flag that stops DirectML is dropped. Same weights. Run it right after script 2. |

## Doc and comment checks

Not part of the model pipeline. Both run from the repo root and need only Python.

| Script | Does |
|---|---|
| `check_docs.py` | Finds every link and written-out path in the repo's text files and checks it resolves. Known non-links are listed in `check_docs_allow.tsv` with the reason. |
| `check_comments.py` | Checks comment edits in `.rs` files against `docs/agent-knowledge/code-comments.md`: code unchanged, doc pointers resolve, nothing lost, sizes. |

## Headcut proof

Needs only Python. Run from the repo root as `python -I tools/headcut_proof.py <output folder> <csv path>`. The script is fixed: it stays the same bytes for every proof run.

| Script | Does |
|---|---|
| `headcut_proof.py` | Reads a Pproni output folder and its subfolders. Writes one CSV row per image: file, EIX, route, cut or not, and the `ma:` mark. Skips segmasks, trace pictures and logs. |

## Rebuilding the shipped model from scratch

```
python "tools/2. export_onnx.py" 384
python "tools/3. quantize_int8.py" models/birefnet_lite_384.onnx
python "tools/4. compare_models.py" models/birefnet_lite_512.onnx models/birefnet_lite_384_int8.onnx
```

Then point `birefnet_model_path` in `src/core/config.rs` at the result (a file
inside `models/`). The `.onnx` files are gitignored - they are build inputs, not
source.

The model the exe embeds today, `birefnet_512_nodeform_op19.onnx`, comes from
`python "tools/2. export_onnx.py"` then `python "tools/5. remove_deformconv.py"`
(side 512, the default). The quantize example above is the older CPU-only route; whether
int8 and the graphics card work together has not been tested.

## Three things that are easy to get wrong

- **`activation_type=QUInt8`, not `QInt8`.** Signed activations give 1.05x;
  unsigned give 1.20x at identical accuracy, because U8S8 is the fast MLAS
  integer path on x86.
- **`Gemm` must be in `op_types_to_quantize`.** The preprocessing pass fuses
  `MatMul+Add` into `Gemm`, so a list of just `Conv, MatMul` silently skips 96
  projection layers - a quarter of runtime.
- **Nothing else belongs in that list.** Adding `LayerNormalization`/`Softmax`,
  or `Relu`/`Add`/`Concat`, collapses the mask to IoU 0.65 with some outputs
  fully empty, for under 5% speed.

And on the consumer side: the session must run at
`GraphOptimizationLevel::Level3`. QDQ triplets only fuse into real int8 kernels
at Level2 and above; at Level1 a quantized model is *slower* than fp32.
