// One voice of Mutable Instruments Rings, following Part::Process with a polyphony of one.
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include <algorithm>
#include <cmath>

#include "rings/dsp/limiter.h"
#include "rings/dsp/resonator.h"
#include "rings/dsp/string.h"
#include "rings/resources.h"
#include "stmlib/dsp/cosine_oscillator.h"
#include "stmlib/dsp/units.h"

using namespace stmlib;

#include "rings/dsp/plucker.h"  // Expects stmlib's names

namespace {

const size_t kBlock = rings::kMaxBlockSize;
const int kMaxStrings = 8;

enum Model { MODAL_ORIGINAL, MODAL, STRING, SYMPATHETIC };

// Four floats at once, which GCC and Clang turn into NEON or SSE.
typedef float Float4 __attribute__((vector_size(16)));

// rings::Resonator with four resonances worked out at a time. The filters are the same. The
// pickup position is smoothed on each resonance's level instead of being recomputed every sample.
class ModalBank {
 public:
  void Init() {
    memset(this, 0, sizeof(*this));
  }

  void Process(float frequency, float structure, float brightness, float damping, float position,
               int resolution, const float* in, float* out, float* aux) {
    const int groups = (Configure(frequency, structure, brightness, damping, resolution) + 3) / 4;
    CosineOscillator cosine;
    cosine.Init<COSINE_OSCILLATOR_APPROXIMATE>(position);
    cosine.Start();
    Float4 level[kGroups], step[kGroups];
    for (int g = 0; g < groups; ++g) {
      for (int i = 0; i < 4; ++i) {
        const float want = g * 4 + i < modes_ ? cosine.Next() : 0.0f;
        level[g][i] = started_ ? level_[g][i] : want;
        step[g][i] = (want - level[g][i]) / kBlock;
      }
    }
    started_ = true;
    for (size_t n = 0; n < kBlock; ++n) {
      const float x = in[n] * 0.125f;
      const Float4 input = {x, x, x, x};
      Float4 sum = {0.0f, 0.0f, 0.0f, 0.0f};
      for (int g = 0; g < groups; ++g) {
        level[g] += step[g];
        const Float4 hp = (input - (r_[g] + g_[g]) * s1_[g] - s2_[g]) * h_[g];
        const Float4 up = g_[g] * hp;
        const Float4 bp = up + s1_[g];
        s1_[g] = up + bp;
        const Float4 across = g_[g] * bp;
        s2_[g] += across + across;
        sum += level[g] * bp;
      }
      out[n] = sum[0] + sum[2];
      aux[n] = sum[1] + sum[3];
    }
    for (int g = 0; g < groups; ++g) {
      level_[g] = level[g];
    }
  }

 private:
  static const int kGroups = rings::kMaxModes / 4;

  // Resonator::ComputeFilters, only when something has changed.
  int Configure(float frequency, float structure, float brightness, float damping, int resolution) {
    const float key[5] = {frequency, structure, brightness, damping, float(resolution)};
    if (started_ && !memcmp(key, key_, sizeof(key))) {
      return modes_;
    }
    memcpy(key_, key, sizeof(key));
    float stiffness = Interpolate(rings::lut_stiffness, structure, 256.0f);
    float harmonic = frequency;
    float stretch = 1.0f;
    float q = 500.0f * Interpolate(rings::lut_4_decades, damping, 256.0f);
    float attenuation = 1.0f - structure;
    attenuation *= attenuation;
    attenuation *= attenuation;
    attenuation *= attenuation;
    const float bright = brightness * (1.0f - 0.2f * attenuation);
    float q_loss = bright * (2.0f - bright) * 0.85f + 0.15f;
    const float q_loss_rate = structure * (2.0f - structure) * 0.1f;
    modes_ = 0;
    Svf f;
    for (int i = 0; i < resolution; ++i) {
      float partial = harmonic * stretch;
      if (partial >= 0.49f) {
        partial = 0.49f;
      } else {
        modes_ = i + 1;
      }
      f.set_f_q<FREQUENCY_FAST>(partial, 1.0f + partial * q);
      g_[i / 4][i % 4] = f.g();
      r_[i / 4][i % 4] = f.r();
      h_[i / 4][i % 4] = f.h();
      stretch += stiffness;
      stiffness *= stiffness < 0.0f ? 0.93f : 0.98f;
      q_loss += q_loss_rate * (1.0f - q_loss);
      harmonic += frequency;
      q *= q_loss;
    }
    return modes_;
  }

  Float4 g_[kGroups], r_[kGroups], h_[kGroups], s1_[kGroups], s2_[kGroups], level_[kGroups];
  float key_[5];
  int modes_;
  bool started_;
};

struct Rings {
  Model model;
  int size;  // Resonances or strings
  float frequency, structure, brightness, damping, position;
  float note;
  bool strike;
  Svf excitation;
  rings::Plucker plucker;
  DCBlocker dc;
  rings::Limiter limiter;
  rings::Resonator resonator;
  ModalBank bank;
  rings::String strings[kMaxStrings];
  CosineOscillator lfo[kMaxStrings];
};

float Squash(float x) {
  if (x < 0.5f) {
    x *= 2.0f;
    x *= x;
    x *= x;
    x *= x;
    x *= x;
    return x * 0.5f;
  }
  x = 2.0f - 2.0f * x;
  x *= x;
  x *= x;
  x *= x;
  x *= x;
  return 1.0f - 0.5f * x;
}

// Part::ComputeSympatheticStringsNotes without its chords. The tonic is an octave of the note.
void SympatheticNotes(float note, float parameter, float* out, int count) {
  const float notes[9] = {note - 24.0f,     note - 12.0f, note - 7.01955f,
                          note,             note + 7.01955f, note + 12.0f,
                          note + 19.01955f, note + 24.0f, note + 24.0f};
  const float detune[4] = {0.013f, 0.011f, 0.007f, 0.017f};
  const int first = count - ((count - 1) >> 1);
  for (int i = 0; i < first; ++i) {
    float at = 3.0f;
    if (i) {
      at = parameter * 7.0f;
      parameter += (1.0f - parameter) * 0.2f;
    }
    const int whole = int(at);
    out[i] = notes[whole] + (notes[whole + 1] - notes[whole]) * Squash(at - whole);
    if (i + first < count) {
      out[i + first] = out[i] + detune[i & 3];
    }
  }
}

float Frequency(float note) {
  return SemitonesToRatio(note - 69.0f) * rings::a3;
}

void RenderStrings(Rings* h, float cutoff, float* input, float* out, float* aux) {
  const int count = h->model == STRING ? 1 : h->size;
  float frequencies[kMaxStrings] = {h->frequency};
  if (count > 1) {
    float notes[kMaxStrings];
    SympatheticNotes(h->note, h->structure, notes, count);
    for (int i = 0; i < count; ++i) {
      frequencies[i] = Frequency(notes[i]);
    }
  }
  const float gain = 1.0f / Sqrt(count * 2.0f);
  for (size_t i = 0; i < kBlock; ++i) {
    input[i] *= gain;
  }
  h->excitation.Process<FILTER_MODE_LOW_PASS>(input, input, kBlock);
  if (h->strike) {
    h->plucker.Trigger(h->frequency, cutoff * 8.0f, h->position);
  }
  float burst[kBlock];
  h->plucker.Process(burst, kBlock);
  for (size_t i = 0; i < kBlock; ++i) {
    input[i] += burst[i];
  }
  h->dc.Process(input, kBlock);

  const float s = h->structure;
  const float dispersion = s < 0.24f ? (s - 0.24f) * 4.166f : (s > 0.26f ? (s - 0.26f) * 1.35135f : 0.0f);
  float shared[kBlock];
  for (int i = 0; i < count; ++i) {
    const float lfo = h->lfo[i].Next();
    float brightness = h->brightness;
    float damping = h->damping;
    float position = h->position;
    float glide = 1.0f;
    if (i > 0) {
      brightness *= 2.0f - brightness;
      brightness *= 2.0f - brightness;
      damping = 0.7f + h->damping * 0.27f;
      position += lfo * (0.5f - fabsf(0.5f - h->position)) * 0.9f;
      glide = SemitonesToRatio((brightness - 1.0f) * 36.0f);
    }
    rings::String& string = h->strings[i];
    string.set_dispersion(dispersion);
    string.set_frequency(frequencies[i], glide);
    string.set_brightness(brightness);
    string.set_position(position);
    string.set_damping(damping + float(i) / count * (0.95f - damping));
    string.Process(i ? shared : input, out, aux, kBlock);
    if (!i) {
      for (size_t n = 0; n < kBlock; ++n) {
        shared[n] = 0.2f / count * (out[n] - aux[n]);
      }
    }
  }
}

}  // namespace

extern "C" {

void rings_init(Rings* h, int32_t model, int32_t size) {
  h->model = Model(std::max(0, std::min(3, int(model))));
  const int most = h->model == SYMPATHETIC ? kMaxStrings : int(rings::kMaxModes);
  h->size = std::max(2, std::min(most, int(size)));
  h->strike = false;
  h->excitation.Init();
  h->plucker.Init();
  h->dc.Init(1.0f - 10.0f / rings::kSampleRate);
  h->limiter.Init();
  h->resonator.Init();
  h->resonator.set_resolution(h->size);
  h->bank.Init();
  const float rates[kMaxStrings] = {0.5f, 0.4f, 0.35f, 0.23f, 0.211f, 0.2f, 0.171f};
  const int strings = h->model == STRING ? 1 : h->model == SYMPATHETIC ? h->size : 0;
  for (int i = 0; i < strings; ++i) {
    h->strings[i].Init(h->model == STRING);
    h->lfo[i].Init<COSINE_OSCILLATOR_APPROXIMATE>(kBlock / rings::kSampleRate * rates[i]);
  }
}

Rings* rings_new(void) {
  // Not `new`, so there's no C++ library to link. rings_init sets everything up
  Rings* h = static_cast<Rings*>(calloc(1, sizeof(Rings)));
  if (h) {
    rings_init(h, MODAL, rings::kMaxModes);
  }
  return h;
}

void rings_free(Rings* h) {
  free(h);
}

void rings_strike(Rings* h) {
  h->strike = true;
}

// Everything but the note from 0 to 1. `in_out` holds what to run through it, then its left side.
void rings_render(Rings* h, float note, const float* settings, float* in_out, float* right) {
  h->note = note;
  h->frequency = Frequency(note);
  h->structure = settings[0];
  h->brightness = settings[1];
  h->damping = settings[2];
  h->position = settings[3];

  const float open = h->brightness * (2.0f - h->brightness);
  const float cutoff = std::min(h->frequency * SemitonesToRatio((open - 0.5f) * 96.0f), 0.499f);
  h->excitation.set_f_q<FREQUENCY_DIRTY>(cutoff, 1.5f);
  float input[kBlock];
  std::copy(in_out, in_out + kBlock, input);
  std::fill(in_out, in_out + kBlock, 0.0f);
  std::fill(right, right + kBlock, 0.0f);

  if (h->model <= MODAL) {
    if (h->strike) {
      input[0] += 0.25f * SemitonesToRatio(cutoff * cutoff * 24.0f) / cutoff;
    }
    h->excitation.Process<FILTER_MODE_LOW_PASS>(input, input, kBlock);
    const float brightness = h->brightness * h->brightness;
    if (h->model == MODAL) {
      h->bank.Process(h->frequency, h->structure, brightness, h->damping, h->position, h->size, input,
                      in_out, right);
    } else {
      rings::Resonator& r = h->resonator;
      r.set_frequency(h->frequency);
      r.set_structure(h->structure);
      r.set_brightness(brightness);
      r.set_position(h->position);
      r.set_damping(h->damping);
      r.Process(input, in_out, right, kBlock);
    }
  } else {
    RenderStrings(h, cutoff, input, in_out, right);
  }
  h->strike = false;
  // The module turns SYMPATHETIC down to 1.0, for its eight strings
  h->limiter.Process(in_out, right, kBlock, 1.4f);
}

}  // extern "C"
