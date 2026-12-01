import type { ComponentProps, ComponentType } from "react";

/** One prop factory per view: defaults stay beside the fixtures, each test
 *  overrides only what it cares about. */
export function propsFactory<C extends ComponentType<any>>(
  defaults: ComponentProps<C>,
): (overrides?: Partial<ComponentProps<C>>) => ComponentProps<C> {
  return (overrides = {}) => ({ ...defaults, ...overrides });
}
