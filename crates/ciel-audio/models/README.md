# The two models

The same files as Ciel Android (`apps/android/src/main/assets`) and Ciel Desktop
(`app/public/models`).

- `beat_this_final0_q8.onnx`: Beat This! (CPJKU), the official final0 checkpoint with only its
  matrix products quantized to 8 bits. MIT.
- `vocals_umxhq_int8.onnx`: open-unmix umxhq's vocal model (Sony, Inria). MIT.
