import { create } from "zustand";
import type { RunInput } from "../bindings";

/** The screens behind the sidebar. Memory-only: a desktop app has no URLs. */
export type Route =
  | { name: "projects" }
  | { name: "new"; prefill?: Partial<RunInput> }
  | { name: "run" }
  | { name: "project"; dir: string; tab?: ProjectTab }
  | { name: "settings" };

export type ProjectTab = "essay" | "sections" | "research" | "outline" | "panel";

interface NavState {
  route: Route;
  go: (route: Route) => void;
}

export const useNav = create<NavState>((set) => ({
  route: { name: "projects" },
  go: (route) => set({ route }),
}));
