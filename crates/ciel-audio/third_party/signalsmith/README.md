# Signalsmith Stretch

The time-stretcher AutoMix plays a song faster or slower with, its pitch kept. The same
library Ciel Android and Ciel Desktop's loop decks use.

- `signalsmith-stretch.h`: https://github.com/Signalsmith-Audio/signalsmith-stretch, MIT.
- `signalsmith-linear/`: its `stft.h` and `fft.h`, https://github.com/Signalsmith-Audio/linear, MIT.
- `wrapper.cpp`, `wrapper.h`: the C interface from the `signalsmith-stretch` crate 0.1.3
  (https://github.com/colinmarc/signalsmith-stretch-rs), MIT. Copied rather than used as
  a dependency because the crate needs LLVM installed to build.
