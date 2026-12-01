#include <vector.h>
#include <filter.h>
#include <complex.h>
#define N 100
float pm a_pm[N], b_pm[N], o_pm[N];
float dm c_dm[N];
float x_dm[N], y_dm[N], coef_dm[N];
float pm coef[16];
float state[17];
complex_float cin[64], ctmp[64], cout[64];
complex_float pm tw[32];
volatile unsigned out[16];
#define TIME(i, call) for (p = 0; p < 2; p++) { \
  asm volatile("%0 = emuclk;" : "=d"(t0)); call; asm volatile("%0 = emuclk;" : "=d"(t1)); \
  out[2 * (i) + p] = t1 - t0; }
void test_simd(void) {
  unsigned t0, t1; int p;
  TIME(0, vecsaddf(a_pm, 1.0f, o_pm, N));
  TIME(1, vecvmltf(a_pm, b_pm, c_dm, N));
  TIME(2, firf(x_dm, y_dm, coef, state, N, 16));
  TIME(3, cfft(cin, ctmp, cout, tw, 1, 64));
  TIME(4, (void)vecdotf(x_dm, y_dm, N));
}
