// Springs for the UI. Same integrator as crates/astra-core/src/motion.rs, both
// adapted from Coucou's core/anim.ts (MIT, © 2026 Louis Raillé): semi-implicit
// Euler sub-stepped at 240 Hz, parametrised by response (s) and damping fraction.

import physics from "../tokens/physics.json";

export interface SpringToken {
  response: number;
  damping: number;
}

export type SpringName = keyof typeof physics.springs;

export const springs: Record<SpringName, SpringToken> = physics.springs;

const SUBSTEP = 1 / 240;

export class Spring {
  value: number;
  target: number;
  velocity = 0;
  private omega = 0;
  private zeta = 0;

  constructor(value: number, token: SpringToken = springs.gentle) {
    this.value = value;
    this.target = value;
    this.configure(token);
  }

  configure(token: SpringToken): this {
    this.omega = (2 * Math.PI) / Math.max(0.01, token.response);
    this.zeta = Math.max(0, token.damping);
    return this;
  }

  to(target: number, token?: SpringToken): this {
    if (token) this.configure(token);
    this.target = target;
    return this;
  }

  jump(value: number): this {
    this.value = value;
    this.target = value;
    this.velocity = 0;
    return this;
  }

  step(dt: number): void {
    const t = Math.min(Math.max(dt, 0), 0.1);
    const steps = Math.max(1, Math.ceil(t / SUBSTEP));
    const h = t / steps;
    for (let i = 0; i < steps; i++) {
      const acc = this.omega * this.omega * (this.target - this.value) - 2 * this.zeta * this.omega * this.velocity;
      this.velocity += acc * h;
      this.value += this.velocity * h;
    }
  }

  settled(eps = 0.01): boolean {
    return Math.abs(this.target - this.value) < eps && Math.abs(this.velocity) < eps * 10;
  }

  /** Steps and snaps to the target once settled. Returns true while still moving. */
  advance(dt: number, eps = 0.01): boolean {
    this.step(dt);
    if (this.settled(eps)) {
      this.value = this.target;
      this.velocity = 0;
      return false;
    }
    return true;
  }
}
