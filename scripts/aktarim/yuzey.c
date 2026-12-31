/* Üçgen ağı geometri çekirdeği (fit_deri.py ve olc_yuzey.py; yuzey.py derler ve çağırır).
   BVH ile gerçek en yakın nokta, işaretli ışın sayımıyla sarım sayısı (içeri/dışarı) ve üçgen-üçgen kesişme. Izgara yok. */
#include <math.h>
#include <stdlib.h>
#include <string.h>
typedef double R;
typedef struct { R lo[3], hi[3]; int l, r, a, n; } Dugum;
typedef struct { const R *V; const int *F; int nf; int *s; Dugum *d; int nd; } Agac;
#define P(t, i) (g->V + 3 * g->F[3 * (t) + (i)])
static inline R nk(const R *a, const R *b) { return a[0]*b[0]+a[1]*b[1]+a[2]*b[2]; }
static inline void fark(R *o, const R *a, const R *b) { for (int i = 0; i < 3; i++) o[i] = a[i]-b[i]; }
static inline void capraz(R *o, const R *a, const R *b) { o[0]=a[1]*b[2]-a[2]*b[1]; o[1]=a[2]*b[0]-a[0]*b[2]; o[2]=a[0]*b[1]-a[1]*b[0]; }
static R *K_; static int E_;
#pragma omp threadprivate(K_, E_)
static int kar(const void *x, const void *y) { R a = K_[3 * *(int *)x + E_], b = K_[3 * *(int *)y + E_]; return (a > b) - (a < b); }
static int kur(Agac *g, R *k, int a, int n) {
    int id = g->nd++; Dugum *d = g->d + id;
    for (int i = 0; i < 3; i++) { d->lo[i] = 1e300; d->hi[i] = -1e300; }
    for (int j = a; j < a + n; j++) for (int c = 0; c < 3; c++) { const R *p = P(g->s[j], c); for (int i = 0; i < 3; i++) { if (p[i] < d->lo[i]) d->lo[i] = p[i]; if (p[i] > d->hi[i]) d->hi[i] = p[i]; } }
    d->a = a; d->n = n; d->l = d->r = -1;
    if (n <= 4) return id;
    int e = 0; R w = -1; for (int i = 0; i < 3; i++) if (d->hi[i] - d->lo[i] > w) { w = d->hi[i] - d->lo[i]; e = i; }
    K_ = k; E_ = e; qsort(g->s + a, n, sizeof(int), kar);
    int l = kur(g, k, a, n / 2), r = kur(g, k, a + n / 2, n - n / 2);
    g->d[id].l = l; g->d[id].r = r; return id;
}
void *agac(const R *V, const int *F, int nf) {
    Agac *g = calloc(1, sizeof *g); g->V = V; g->F = F; g->nf = nf; g->s = malloc(nf * sizeof(int)); g->d = malloc((2 * (size_t)nf + 1) * sizeof(Dugum));
    R *k = malloc(3 * (size_t)nf * sizeof(R));
    for (int t = 0; t < nf; t++) { g->s[t] = t; for (int i = 0; i < 3; i++) k[3*t+i] = P(t,0)[i] + P(t,1)[i] + P(t,2)[i]; }
    kur(g, k, 0, nf); free(k); return g;
}
void birak(void *h) { Agac *g = h; free(g->s); free(g->d); free(g); }
static R ucgen(const R *p, const R *a, const R *b, const R *c, R *u, R *v) { /* Ericson; dönen kare uzaklık, nokta = a + u(b-a) + v(c-a) */
    R ab[3], ac[3], ap[3], bp[3], cp[3]; fark(ab,b,a); fark(ac,c,a); fark(ap,p,a);
    R d1 = nk(ab,ap), d2 = nk(ac,ap);
    if (d1 <= 0 && d2 <= 0) { *u = 0; *v = 0; goto son; }
    fark(bp,p,b); R d3 = nk(ab,bp), d4 = nk(ac,bp);
    if (d3 >= 0 && d4 <= d3) { *u = 1; *v = 0; goto son; }
    R vc = d1*d4 - d3*d2; if (vc <= 0 && d1 >= 0 && d3 <= 0) { *u = d1 / (d1 - d3 + 1e-300); *v = 0; goto son; }
    fark(cp,p,c); R d5 = nk(ab,cp), d6 = nk(ac,cp);
    if (d6 >= 0 && d5 <= d6) { *u = 0; *v = 1; goto son; }
    R vb = d5*d2 - d1*d6; if (vb <= 0 && d2 >= 0 && d6 <= 0) { *u = 0; *v = d2 / (d2 - d6 + 1e-300); goto son; }
    R va = d3*d6 - d5*d4; if (va <= 0 && (d4-d3) >= 0 && (d5-d6) >= 0) { R w = (d4-d3) / ((d4-d3) + (d5-d6) + 1e-300); *u = 1-w; *v = w; goto son; }
    R m = va + vb + vc; if (m == 0) { *u = *v = 0; } else { *u = vb / m; *v = vc / m; }
son:;
    R s = 0; for (int i = 0; i < 3; i++) { R q = a[i] + *u * ab[i] + *v * ac[i] - p[i]; s += q*q; } return s;
}
static inline R kutu(const Dugum *d, const R *p) { R s = 0; for (int i = 0; i < 3; i++) { R q = p[i] < d->lo[i] ? d->lo[i]-p[i] : p[i] > d->hi[i] ? p[i]-d->hi[i] : 0; s += q*q; } return s; }
void yakin(void *h, const R *Q, long n, R *D, int *T, R *UV) {
    Agac *g = h;
#pragma omp parallel for schedule(dynamic, 512)
    for (long q = 0; q < n; q++) {
        const R *p = Q + 3*q; R e = 1e300, bu = 0, bv = 0; int bt = -1, y[128], s = 0; y[s++] = 0;
        while (s) { Dugum *d = g->d + y[--s]; if (kutu(d, p) >= e) continue;
            if (d->l < 0) { for (int j = d->a; j < d->a + d->n; j++) { int t = g->s[j]; R u, v, x = ucgen(p, P(t,0), P(t,1), P(t,2), &u, &v); if (x < e) { e = x; bt = t; bu = u; bv = v; } } }
            else { R a = kutu(g->d + d->l, p), b = kutu(g->d + d->r, p); if (a < b) { y[s++] = d->r; y[s++] = d->l; } else { y[s++] = d->l; y[s++] = d->r; } } }
        D[q] = sqrt(e); T[q] = bt; UV[2*q] = bu; UV[2*q+1] = bv; }
}
/* işaretli ışın: k yönü için kesişmelerin işaretli toplamı = sarım sayısı (kapalı ağ). enk/ent: ilk kesişme uzaklığı ve üçgeni (isteğe bağlı) */
void isin(void *h, const R *Q, const R *Y, int tek, long n, int *S, R *enk, int *ent) {
    Agac *g = h;
#pragma omp parallel for schedule(dynamic, 512)
    for (long q = 0; q < n; q++) {
        const R *o = Q + 3*q, *d = tek ? Y : Y + 3*q; int y[128], s = 0, w = 0, bt = -1; R bs = 1e300; y[s++] = 0;
        while (s) { Dugum *k = g->d + y[--s]; R a = 0, b = 1e300;
            for (int i = 0; i < 3; i++) { R iv = 1 / (d[i] == 0 ? 1e-300 : d[i]), t0 = (k->lo[i]-o[i])*iv, t1 = (k->hi[i]-o[i])*iv; if (t0 > t1) { R z = t0; t0 = t1; t1 = z; } if (t0 > a) a = t0; if (t1 < b) b = t1; }
            if (a > b * (1 + 1e-12) + 1e-12) continue;
            if (k->l >= 0) { y[s++] = k->l; y[s++] = k->r; continue; }
            for (int j = k->a; j < k->a + k->n; j++) { int t = g->s[j]; R e1[3], e2[3], pv[3], tv[3], qv[3]; fark(e1, P(t,1), P(t,0)); fark(e2, P(t,2), P(t,0)); capraz(pv, d, e2);
                R det = nk(e1, pv); if (det == 0) continue; fark(tv, o, P(t,0)); R u = nk(tv, pv) / det; if (u < 0 || u > 1) continue; capraz(qv, tv, e1);
                R v = nk(d, qv) / det; if (v < 0 || u + v > 1) continue; R x = nk(e2, qv) / det; if (x <= 0) continue; w += det < 0 ? 1 : -1; if (x < bs) { bs = x; bt = t; } } }
        S[q] = w; if (enk) { enk[q] = bs; ent[q] = bt; } }
}
static int kenar_kes(const R *a, const R *b, const R *p, const R *q, const R *r) { /* ab doğru parçası üçgeni (iç) keser mi */
    R d[3], e1[3], e2[3], h[3], s[3], k[3]; fark(d,b,a); fark(e1,q,p); fark(e2,r,p); capraz(h,d,e2); R det = nk(e1,h);
    if (fabs(det) < 1e-18) return 0; fark(s,a,p); R u = nk(s,h)/det; if (u <= 1e-9 || u >= 1-1e-9) return 0; capraz(k,s,e1); R v = nk(d,k)/det; if (v <= 1e-9 || u+v >= 1-1e-9) return 0;
    R t = nk(e2,k)/det; return t > 1e-9 && t < 1-1e-9;
}
long kesisme(void *h, int *isaret) { /* ortak köşesi olmayan kesişen üçgen çifti sayısı; isaret[t]=1 */
    Agac *g = h; long top = 0;
#pragma omp parallel for schedule(dynamic, 256) reduction(+:top)
    for (int t = 0; t < g->nf; t++) {
        const R *a[3] = { P(t,0), P(t,1), P(t,2) }; R lo[3], hi[3];
        for (int i = 0; i < 3; i++) { lo[i] = fmin(a[0][i], fmin(a[1][i], a[2][i])); hi[i] = fmax(a[0][i], fmax(a[1][i], a[2][i])); }
        int y[128], s = 0; y[s++] = 0;
        while (s) { Dugum *k = g->d + y[--s]; int dis = 0; for (int i = 0; i < 3; i++) if (k->lo[i] > hi[i] || k->hi[i] < lo[i]) dis = 1; if (dis) continue;
            if (k->l >= 0) { y[s++] = k->l; y[s++] = k->r; continue; }
            for (int j = k->a; j < k->a + k->n; j++) { int u = g->s[j]; if (u <= t) continue; int ort = 0; for (int x = 0; x < 3; x++) for (int z = 0; z < 3; z++) if (g->F[3*t+x] == g->F[3*u+z]) ort++; if (ort) continue;
                const R *b[3] = { P(u,0), P(u,1), P(u,2) }; int c = 0;
                for (int e = 0; e < 3 && !c; e++) c = kenar_kes(a[e], a[(e+1)%3], b[0], b[1], b[2]) || kenar_kes(b[e], b[(e+1)%3], a[0], a[1], a[2]);
                if (c) { top++; isaret[t] = 1; isaret[u] = 1; } } } }
    return top;
}
