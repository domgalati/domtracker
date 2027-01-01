// One voice of Mutable Instruments Plaits: the engine itself, without the module's own envelope and
// low-pass gate, since DomTracker has its own.
#include <stdint.h>
#include <stdlib.h>

#include <algorithm>
#include <new>

#include "plaits/dsp/engine/additive_engine.h"
#include "plaits/dsp/engine/bass_drum_engine.h"
#include "plaits/dsp/engine/chord_engine.h"
#include "plaits/dsp/engine/grain_engine.h"
#include "plaits/dsp/engine/hi_hat_engine.h"
#include "plaits/dsp/engine/snare_drum_engine.h"
#include "plaits/dsp/engine/speech_engine.h"
#include "plaits/dsp/engine2/chiptune_engine.h"
#include "plaits/dsp/engine2/six_op_engine.h"
#include "plaits/dsp/engine2/string_machine_engine.h"
#include "plaits/dsp/engine2/wave_terrain_engine.h"
#include "plaits/resources.h"
#include "stmlib/dsp/limiter.h"
#include "stmlib/utils/buffer_allocator.h"

// The engines' base class mentions this, and there's no C++ library to provide it
extern "C" __attribute__((weak)) void __cxa_pure_virtual() { abort(); }

namespace {

const size_t kBlock = plaits::kMaxBlockSize;
// The engines smooth their settings once a step, so keep to the module's
const size_t kStep = plaits::kBlockSize;
// What the module shares between its engines
const size_t kMemory = 16384;

enum Model {
  SIX_OP_1, SIX_OP_2, SIX_OP_3, CHORD, STRING_MACHINE, CHIPTUNE, SPEECH,
  ADDITIVE, GRAIN, WAVE_TERRAIN, BASS_DRUM, SNARE_DRUM, HI_HAT, MODEL_COUNT
};

// As the module sets them. Below zero goes through the limiter.
const float kGain[MODEL_COUNT] = {
  1.0f, 1.0f, 1.0f, 0.8f, 0.8f, 0.5f, -0.7f, 0.8f, 0.7f, 0.7f, 0.8f, 0.8f, 0.8f
};

struct Plaits {
  plaits::SixOpEngine six_op;
  plaits::ChordEngine chord;
  plaits::StringMachineEngine string_machine;
  plaits::ChiptuneEngine chiptune;
  plaits::SpeechEngine speech;
  plaits::AdditiveEngine additive;
  plaits::GrainEngine grain;
  plaits::WaveTerrainEngine wave_terrain;
  plaits::BassDrumEngine bass_drum;
  plaits::SnareDrumEngine snare_drum;
  plaits::HiHatEngine hi_hat;
  stmlib::Limiter limiter;
  plaits::Engine* engine;
  int model;
  bool strike, held;
  alignas(16) uint8_t memory[kMemory];
};

plaits::Engine* EngineFor(Plaits* h, int model) {
  switch (model) {
    case CHORD: return &h->chord;
    case STRING_MACHINE: return &h->string_machine;
    case CHIPTUNE: return &h->chiptune;
    case SPEECH: return &h->speech;
    case ADDITIVE: return &h->additive;
    case GRAIN: return &h->grain;
    case WAVE_TERRAIN: return &h->wave_terrain;
    case BASS_DRUM: return &h->bass_drum;
    case SNARE_DRUM: return &h->snare_drum;
    case HI_HAT: return &h->hi_hat;
    default: return &h->six_op;
  }
}

}  // namespace

extern "C" {

// Changes model, and silences whatever was sounding.
void plaits_init(Plaits* h, int32_t model) {
  h->model = std::max(0, std::min(MODEL_COUNT - 1, int(model)));
  h->engine = EngineFor(h, h->model);
  h->strike = h->held = false;
  h->limiter.Init();
  std::fill(h->memory, h->memory + kMemory, 0);
  stmlib::BufferAllocator allocator(h->memory, kMemory);
  h->engine->Init(&allocator);
  if (h->model <= SIX_OP_3) {
    h->engine->LoadUserData(plaits::fm_patches_table[h->model]);
  }
  h->engine->Reset();
}

Plaits* plaits_new(void) {
  void* memory = calloc(1, sizeof(Plaits));
  if (!memory) {
    return NULL;
  }
  // In place, so there's no C++ library to link
  Plaits* h = new (memory) Plaits;
  plaits_init(h, SIX_OP_1);
  return h;
}

void plaits_free(Plaits* h) {
  free(h);
}

void plaits_strike(Plaits* h) {
  h->strike = h->held = true;
}

void plaits_release(Plaits* h) {
  h->held = false;
}

// `settings` are harmonics, timbre and morph, from 0 to 1.
void plaits_render(Plaits* h, float note, const float* settings, float* out, float* aux) {
  plaits::EngineParameters p;
  if (h->model == CHIPTUNE) {
    p.trigger = plaits::TRIGGER_UNPATCHED;  // Whole chords, instead of its arpeggiator
  } else {
    p.trigger = (h->strike ? plaits::TRIGGER_RISING_EDGE : 0) | (h->held ? plaits::TRIGGER_HIGH : 0);
  }
  p.note = note;
  p.harmonics = settings[0];
  p.timbre = settings[1];
  p.morph = settings[2];
  p.accent = 0.8f;  // As the module does with nothing plugged in
  bool enveloped = false;
  for (size_t at = 0; at < kBlock; at += kStep) {
    h->engine->Render(p, out + at, aux + at, kStep, &enveloped);
    p.trigger &= ~plaits::TRIGGER_RISING_EDGE;
  }
  h->strike = false;
  float gain = kGain[h->model];
  if (gain < 0.0f) {
    h->limiter.Process(-gain, out, kBlock);
    gain = 1.0f;
  }
  for (size_t i = 0; i < kBlock; ++i) {
    out[i] = std::max(-1.0f, std::min(1.0f, out[i] * gain));
    aux[i] = std::max(-1.0f, std::min(1.0f, aux[i] * gain));
  }
}

}  // extern "C"
