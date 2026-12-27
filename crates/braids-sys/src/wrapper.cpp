#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#include "braids/host_rate.h"
#include "braids/macro_oscillator.h"

struct BraidsOsc {
  braids::MacroOscillator osc;
  uint8_t sync[24];
};

extern "C" {

void braids_set_host_sample_rate(int32_t rate) {
  braids::SetHostSampleRate(rate);
}

int16_t braids_host_pitch_offset(void) {
  return braids::host_rate.pitch_offset;
}

BraidsOsc* braids_new(void) {
  BraidsOsc* h = static_cast<BraidsOsc*>(calloc(1, sizeof(BraidsOsc)));
  if (!h) {
    return nullptr;
  }
  h->osc.Init();
  h->osc.set_shape(braids::MACRO_OSC_SHAPE_CSAW);
  h->osc.set_pitch(60 << 7);
  h->osc.set_parameters(16384, 16384);
  return h;
}

void braids_free(BraidsOsc* h) {
  free(h);
}

void braids_init(BraidsOsc* h) {
  memset(h->sync, 0, sizeof(h->sync));
  h->osc.Init();
}

void braids_set_shape(BraidsOsc* h, uint8_t shape) {
  if (shape >= braids::MACRO_OSC_SHAPE_LAST) {
    shape = 0;
  }
  h->osc.set_shape(static_cast<braids::MacroOscillatorShape>(shape));
}

void braids_set_pitch(BraidsOsc* h, int16_t pitch) {
  h->osc.set_pitch(pitch);
}

void braids_set_parameters(BraidsOsc* h, int16_t timbre, int16_t color) {
  h->osc.set_parameters(timbre, color);
}

void braids_strike(BraidsOsc* h) {
  h->osc.Strike();
}

void braids_render(BraidsOsc* h, int16_t* out_24) {
  h->osc.Render(h->sync, out_24, 24);
}

}  // extern "C"
