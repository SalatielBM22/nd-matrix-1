#include <vector.h>
#include <filter.h>
#define N 100
float pm a2_pm[N], o2_pm[N];
float pm bq_coef[10];
float bq_state[4], bq_x[N], bq_y[N];
extern volatile unsigned out[16];
#define TIME2(i, call) for (p = 0; p < 2; p++) { \
  asm volatile("%0 = emuclk;" : "=d"(t0)); call; asm volatile("%0 = emuclk;" : "=d"(t1)); \
  out[2 * (i) + p] = t1 - t0; }
void test_nosimd(void) {
  unsigned t0, t1; int p;
  TIME2(5, vecsmltf(a2_pm, 2.0f, o2_pm, N));
  TIME2(6, biquad(bq_x, bq_y, bq_coef, bq_state, N, 2));
}
