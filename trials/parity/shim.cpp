// The Android analyser's answer as JSON under the Rust port's names, for the comparison.
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include "audio_analysis.h"
#include "resampler.h"

using namespace ciel::smart;

namespace {
void Num(std::string& out, double value) {
  char buffer[40];
  snprintf(buffer, sizeof buffer, "%.17g", value);
  out += buffer;
}
void Field(std::string& out, const char* name) {
  if (out.size() > 1) out += ',';
  out += '"';
  out += name;
  out += "\":";
}
void Doubles(std::string& out, const char* name, const std::vector<double>& values) {
  Field(out, name);
  out += '[';
  for (size_t i = 0; i < values.size(); ++i) {
    if (i) out += ',';
    Num(out, values[i]);
  }
  out += ']';
}
void Points(std::string& out, const char* name, const std::vector<EnergyPoint>& points) {
  Field(out, name);
  out += '[';
  for (size_t i = 0; i < points.size(); ++i) {
    if (i) out += ',';
    out += "{\"time\":";
    Num(out, points[i].time);
    out += ",\"energy\":";
    Num(out, points[i].energy);
    out += '}';
  }
  out += ']';
}
void Cues(std::string& out, const char* name, const std::vector<MixCuePoint>& cues) {
  Field(out, name);
  out += '[';
  for (size_t i = 0; i < cues.size(); ++i) {
    if (i) out += ',';
    out += "{\"time\":";
    Num(out, cues[i].time);
    out += ",\"score\":";
    Num(out, cues[i].score);
    out += ",\"kind\":\"" + cues[i].type + "\"}";
  }
  out += ']';
}
}

extern "C" char* android_analyse(const float* samples, size_t count, double rate, double duration) {
  const AnalysisResult r = AnalyzeAudio(std::vector<float>(samples, samples + count), rate, duration);
  std::string out = "{";
  const std::pair<const char*, double> numbers[] = {
    {"duration", r.duration}, {"bpm", r.bpm}, {"beat_interval", r.beat_interval},
    {"first_beat", r.first_beat}, {"beat_confidence", r.beat_confidence},
    {"key_confidence", r.key_confidence}, {"audible_start_time", r.audible_start_time},
    {"pickup_time", r.pickup_time}, {"pickup_confidence", r.pickup_confidence},
    {"mix_in_time", r.mix_in_time}, {"mix_in_confidence", r.mix_in_confidence},
    {"intro_end_time", r.intro_end_time}, {"outro_start_time", r.outro_start_time},
    {"content_end_time", r.content_end_time}, {"mix_out_time", r.mix_out_time},
    {"loudness_lufs", r.loudness_lufs}, {"peak_dbfs", r.peak_dbfs},
    {"dynamic_range_db", r.dynamic_range_db}, {"vocal_probability", r.vocal_probability},
  };
  for (const auto& [name, value] : numbers) {
    Field(out, name);
    Num(out, value);
  }
  Field(out, "key");
  out += '"' + r.key + '"';
  Doubles(out, "beats", r.beats);
  Doubles(out, "downbeats", r.downbeats);
  Doubles(out, "phrase_boundaries", r.phrase_boundaries);
  Doubles(out, "chroma", r.chroma);
  Doubles(out, "vocal_activity_mask", r.vocal_activity_mask);
  Field(out, "phrases");
  out += '[';
  for (size_t i = 0; i < r.phrases.size(); ++i) {
    if (i) out += ',';
    out += "{\"start\":";
    Num(out, r.phrases[i].start);
    out += ",\"end\":";
    Num(out, r.phrases[i].end);
    out += ",\"kind\":\"" + r.phrases[i].type + "\",\"confidence\":";
    Num(out, r.phrases[i].confidence);
    out += '}';
  }
  out += ']';
  Points(out, "energy_curve", r.energy_curve);
  Points(out, "low_energy_curve", r.low_energy_curve);
  Points(out, "mid_energy_curve", r.mid_energy_curve);
  Points(out, "high_energy_curve", r.high_energy_curve);
  Cues(out, "mix_in_candidates", r.mix_in_candidates);
  Cues(out, "mix_out_candidates", r.mix_out_candidates);
  out += '}';
  char* copy = static_cast<char*>(std::malloc(out.size() + 1));
  std::memcpy(copy, out.c_str(), out.size() + 1);
  return copy;
}

extern "C" float* android_resample(const float* input, size_t count, double from, double to, size_t* length) {
  const std::vector<float> out = Resample(std::vector<float>(input, input + count), from, to);
  *length = out.size();
  float* copy = static_cast<float*>(std::malloc(out.size() * sizeof(float) + 1));
  std::memcpy(copy, out.data(), out.size() * sizeof(float));
  return copy;
}

extern "C" void android_free(void* pointer) { std::free(pointer); }
