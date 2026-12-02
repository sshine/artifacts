/**
 * Fixed-step integrators.
 *
 * Euler exists here only because the zensical.org hero uses it and the Aizawa
 * system is forgiving enough to survive it. Every other system in the
 * catalogue asks for RK4, and Rabinovich-Fabrikant falls apart without it.
 *
 * A system's derivative writes into a caller-supplied array rather than
 * returning one, so a running swarm allocates nothing per step.
 */

export function createIntegrator(dimension) {
  const k1 = new Float64Array(dimension);
  const k2 = new Float64Array(dimension);
  const k3 = new Float64Array(dimension);
  const k4 = new Float64Array(dimension);
  const mid = new Float64Array(dimension);

  function euler(system, state, values) {
    const h = system.dt;
    system.derivative(state, values, k1);
    for (let i = 0; i < dimension; i++) state[i] += h * k1[i];
  }

  function rk4(system, state, values) {
    const h = system.dt;

    system.derivative(state, values, k1);
    for (let i = 0; i < dimension; i++) mid[i] = state[i] + (h / 2) * k1[i];

    system.derivative(mid, values, k2);
    for (let i = 0; i < dimension; i++) mid[i] = state[i] + (h / 2) * k2[i];

    system.derivative(mid, values, k3);
    for (let i = 0; i < dimension; i++) mid[i] = state[i] + h * k3[i];

    system.derivative(mid, values, k4);
    for (let i = 0; i < dimension; i++) {
      state[i] += (h / 6) * (k1[i] + 2 * k2[i] + 2 * k3[i] + k4[i]);
    }
  }

  return (system, state, values) => {
    if (system.integrator === "euler") euler(system, state, values);
    else rk4(system, state, values);
  };
}
