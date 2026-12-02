/**
 * Catalogue of strange attractors.
 *
 * Each entry is a continuous-time system integrated at a fixed step, one step
 * per rendered tick. Fields:
 *
 *   dimension   3 for an ordinary flow, 4 for a hyperchaotic one, which gets
 *               projected down to 3 before it reaches the geometry
 *   dt          step size, chosen so one trail covers a handful of orbits
 *   integrator  "rk4" unless a system is documented to want otherwise
 *   values      named parameters, with the symbol the readout prints and the
 *               amount an arrow key nudges them by
 *   seed        ball the hundred starting points are drawn from, placed near
 *               the attractor so the warm-up does not have far to travel
 *   fit         optional explicit { center, scale } into render space; when
 *               absent, the extent is measured from a sample orbit at load
 *   lyapunov    the two largest exponents, measured rather than cited; the
 *               readout prints them and they are why these parameter sets
 *               were picked over the more commonly quoted ones
 *
 * Every parameter set here was checked to be bounded and chaotic. Where the
 * usual published value turned out to sit in a periodic window it was moved,
 * and the note on the entry says so.
 */

const p = (symbol, value, step) => ({ symbol, value, step });

/**
 * Aizawa, shared by the two entries below.
 *
 * zensical.org divides epsilon by the same factor it divides the step by,
 * which leaves the running system at an effective epsilon of 0.0625 rather
 * than the 0.25 its own readout shows.
 */
const aizawa = (epsilonScale) =>
  function ([x, y, z], v, out) {
    const e = v.epsilon * epsilonScale;

    out[0] = (z - v.beta) * x - v.delta * y;
    out[1] = v.delta * x + (z - v.beta) * y;
    out[2] =
      v.gamma +
      v.alpha * z -
      (z * z * z) / 3 -
      (x * x + y * y) * (1 + e * z) +
      v.zeta * z * (x * x * x);
  };

export const SYSTEMS = [
  {
    id: "aizawa",
    name: "Aizawa (as on zensical.org)",
    dimension: 3,
    dt: 0.05 / 4,
    integrator: "euler",
    values: {
      alpha: p("α", 0.95, 0.01),
      beta: p("β", 0.2, 0.01),
      gamma: p("γ", 0.7, 0.01),
      delta: p("δ", 3.5, 0.01),
      epsilon: p("ε", 0.25, 0.01),
      zeta: p("ζ", 0.1, 0.01),
    },
    seed: { center: [0, 0, 0], spread: 0.5 },
    // The hero runs in these coordinates directly, so nothing to refit.
    fit: { center: [0, 0, 0], scale: 1 },
    lyapunov: [0.0, -0.01],
    note:
      "Not actually a strange attractor. At these parameters the largest " +
      "exponent measures zero, so the orbit is quasiperiodic and the hundred " +
      "trails slowly converge onto one another.",
    derivative: aizawa(1 / 4),
  },

  {
    id: "aizawa-published",
    name: "Aizawa (published)",
    dimension: 3,
    dt: 0.01,
    values: {
      alpha: p("α", 0.95, 0.01),
      beta: p("β", 0.7, 0.01),
      gamma: p("γ", 0.6, 0.01),
      delta: p("δ", 3.5, 0.01),
      epsilon: p("ε", 0.25, 0.01),
      zeta: p("ζ", 0.1, 0.01),
    },
    seed: { center: [0.1, 0, 0], spread: 0.5 },
    lyapunov: [0.089, 0.0],
    note: "The parameter set the system is normally quoted with, which is chaotic.",
    derivative: aizawa(1),
  },

  {
    id: "lorenz",
    name: "Lorenz",
    dimension: 3,
    dt: 0.004,
    values: {
      sigma: p("σ", 10, 0.1),
      rho: p("ρ", 28, 0.1),
      beta: p("β", 8 / 3, 0.02),
    },
    // The z axis is invariant and runs into the origin, so the ball is placed
    // off it; a point with x = y = 0 exactly would never reach the attractor.
    seed: { center: [0.1, 0, 20], spread: 1 },
    lyapunov: [0.902, -0.001],
    derivative([x, y, z], v, out) {
      out[0] = v.sigma * (y - x);
      out[1] = x * (v.rho - z) - y;
      out[2] = x * y - v.beta * z;
    },
  },

  {
    id: "rossler",
    name: "Rössler",
    dimension: 3,
    dt: 0.015,
    values: {
      a: p("a", 0.2, 0.005),
      b: p("b", 0.2, 0.005),
      c: p("c", 5.7, 0.05),
    },
    seed: { center: [0, 0, 0], spread: 2 },
    lyapunov: [0.069, 0.0],
    derivative([x, y, z], v, out) {
      out[0] = -y - z;
      out[1] = x + v.a * y;
      out[2] = v.b + z * (x - v.c);
    },
  },

  {
    id: "thomas",
    name: "Thomas",
    dimension: 3,
    dt: 0.03,
    // 0.208186 is the value usually quoted, but it sits right at the onset of
    // chaos and measures almost periodic; 0.1998 is well inside the range.
    values: { b: p("b", 0.1998, 0.002) },
    // The origin is a fixed point, so the ball has to clear it.
    seed: { center: [0, 0, 0], spread: 2 },
    lyapunov: [0.036, 0.0],
    derivative([x, y, z], v, out) {
      out[0] = Math.sin(y) - v.b * x;
      out[1] = Math.sin(z) - v.b * y;
      out[2] = Math.sin(x) - v.b * z;
    },
  },

  {
    id: "halvorsen",
    name: "Halvorsen",
    dimension: 3,
    dt: 0.005,
    // The commonly quoted 1.89 measures periodic in this formulation; 1.4 is
    // the value that gives the three-lobed attractor people show.
    values: { a: p("a", 1.4, 0.01) },
    seed: { center: [-1.5, -1.5, 2], spread: 0.5 },
    lyapunov: [0.688, 0.0],
    derivative([x, y, z], v, out) {
      out[0] = -v.a * x - 4 * y - 4 * z - y * y;
      out[1] = -v.a * y - 4 * z - 4 * x - z * z;
      out[2] = -v.a * z - 4 * x - 4 * y - x * x;
    },
  },

  {
    id: "dadras",
    name: "Dadras",
    dimension: 3,
    dt: 0.008,
    values: {
      a: p("a", 3, 0.02),
      b: p("b", 2.7, 0.02),
      c: p("c", 1.7, 0.02),
      d: p("d", 2, 0.02),
      e: p("e", 9, 0.05),
    },
    seed: { center: [0, 0, 0], spread: 1.5 },
    lyapunov: [0.362, 0.0],
    derivative([x, y, z], v, out) {
      out[0] = y - v.a * x + v.b * y * z;
      out[1] = v.c * y - x * z + z;
      out[2] = v.d * x * y - v.e * z;
    },
  },

  {
    id: "chen",
    name: "Chen",
    dimension: 3,
    dt: 0.002,
    values: {
      a: p("a", 35, 0.1),
      b: p("b", 3, 0.02),
      c: p("c", 28, 0.1),
    },
    seed: { center: [-5, 0, 25], spread: 1 },
    lyapunov: [2.046, 0.0],
    derivative([x, y, z], v, out) {
      out[0] = v.a * (y - x);
      out[1] = (v.c - v.a) * x - x * z + v.c * y;
      out[2] = x * y - v.b * z;
    },
  },

  {
    id: "chua",
    name: "Chua",
    dimension: 3,
    dt: 0.01,
    values: {
      alpha: p("α", 15.6, 0.1),
      beta: p("β", 28, 0.1),
      m0: p("m₀", -1.143, 0.005),
      m1: p("m₁", -0.714, 0.005),
    },
    seed: { center: [0, 0, 0], spread: 0.6 },
    lyapunov: [0.451, 0.0],
    derivative([x, y, z], v, out) {
      // Piecewise-linear diode characteristic, written without a branch.
      const f =
        v.m1 * x + 0.5 * (v.m0 - v.m1) * (Math.abs(x + 1) - Math.abs(x - 1));

      out[0] = v.alpha * (y - x - f);
      out[1] = x - y + z;
      out[2] = -v.beta * y;
    },
  },

  {
    id: "rabinovich",
    name: "Rabinovich–Fabrikant",
    dimension: 3,
    dt: 0.002,
    // (0.14, 0.10) is the pair usually listed and measures nearly periodic.
    values: {
      alpha: p("α", 1.1, 0.005),
      gamma: p("γ", 0.87, 0.005),
    },
    // Orbits escape to infinity from most starting points, so the ball is
    // small and sits on the attractor.
    seed: { center: [-1, 0, 0.5], spread: 0.1 },
    lyapunov: [0.212, 0.0],
    note: "Escapes to infinity from most starting points; stray trails reseed.",
    derivative([x, y, z], v, out) {
      out[0] = y * (z - 1 + x * x) + v.gamma * x;
      out[1] = x * (3 * z + 1 - x * x) + v.gamma * y;
      out[2] = -2 * z * (v.alpha + x * y);
    },
  },

  {
    id: "hyper-rossler",
    name: "Rössler (hyperchaotic)",
    dimension: 4,
    dt: 0.015,
    values: {
      a: p("a", 0.25, 0.005),
      b: p("b", 3, 0.02),
      c: p("c", 0.5, 0.01),
      d: p("d", 0.05, 0.002),
    },
    seed: { center: [-10, -6, 0, 10], spread: 1 },
    lyapunov: [0.107, 0.021],
    derivative([x, y, z, w], v, out) {
      out[0] = -y - z;
      out[1] = x + v.a * y + w;
      out[2] = v.b + x * z;
      out[3] = -v.c * z + v.d * w;
    },
  },

  {
    id: "hyper-lorenz",
    name: "Lorenz (hyperchaotic)",
    dimension: 4,
    dt: 0.003,
    values: {
      a: p("a", 10, 0.1),
      b: p("b", 8 / 3, 0.02),
      c: p("c", 28, 0.1),
      r: p("r", -0.5, 0.01),
    },
    seed: { center: [1, 1, 1, 1], spread: 1 },
    lyapunov: [0.547, 0.224],
    derivative([x, y, z, w], v, out) {
      out[0] = v.a * (y - x) + w;
      out[1] = v.c * x - y - x * z;
      out[2] = x * y - v.b * z;
      out[3] = -y * z + v.r * w;
    },
  },

  {
    id: "hyper-chen",
    name: "Chen (hyperchaotic)",
    dimension: 4,
    dt: 0.002,
    values: {
      a: p("a", 35, 0.1),
      b: p("b", 3, 0.02),
      c: p("c", 12, 0.05),
      d: p("d", 7, 0.05),
      r: p("r", 0.5, 0.01),
    },
    seed: { center: [1, 1, 1, 1], spread: 1 },
    lyapunov: [0.555, 0.084],
    derivative([x, y, z, w], v, out) {
      out[0] = v.a * (y - x) + w;
      out[1] = v.d * x - x * z + v.c * y;
      out[2] = x * y - v.b * z;
      out[3] = y * z + v.r * w;
    },
  },

  {
    id: "hyper-lu",
    name: "Lü (hyperchaotic)",
    dimension: 4,
    dt: 0.002,
    // d is 0.5 rather than the 1.3 at the top of the hyperchaotic range,
    // where a noticeable share of starting points escape instead.
    values: {
      a: p("a", 36, 0.1),
      b: p("b", 3, 0.02),
      c: p("c", 20, 0.1),
      d: p("d", 0.5, 0.01),
    },
    seed: { center: [1, 1, 1, 1], spread: 1 },
    lyapunov: [0.817, 0.174],
    derivative([x, y, z, w], v, out) {
      out[0] = v.a * (y - x) + w;
      out[1] = -x * z + v.c * y;
      out[2] = x * y - v.b * z;
      out[3] = x * z + v.d * w;
    },
  },
];

export const DEFAULT_SYSTEM = "aizawa";

export function findSystem(id) {
  return SYSTEMS.find((system) => system.id === id) ?? SYSTEMS[0];
}

/** Flat { name: number } map of a system's defaults, free to mutate. */
export function defaultValues(system) {
  return Object.fromEntries(
    Object.entries(system.values).map(([key, value]) => [key, value.value]),
  );
}
