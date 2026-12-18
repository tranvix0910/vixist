// Provider tints and fallback glyphs. Tints are each tool's brand colour, darkened where needed
// so the white glyph keeps AA contrast. Brand marks live in brand-icons.ts; the Lucide glyph is
// used for providers without a usable mark (java, winget, scoop) and for unknown ids.
import type { Component } from "svelte";
import AppWindow from "@lucide/svelte/icons/app-window";
import Beer from "@lucide/svelte/icons/beer";
import Box from "@lucide/svelte/icons/box";
import Boxes from "@lucide/svelte/icons/boxes";
import Candy from "@lucide/svelte/icons/candy";
import Coffee from "@lucide/svelte/icons/coffee";
import Cog from "@lucide/svelte/icons/cog";
import Container from "@lucide/svelte/icons/container";
import Croissant from "@lucide/svelte/icons/croissant";
import FlaskConical from "@lucide/svelte/icons/flask-conical";
import Hammer from "@lucide/svelte/icons/hammer";
import IceCreamCone from "@lucide/svelte/icons/ice-cream-cone";
import Layers from "@lucide/svelte/icons/layers";
import Package from "@lucide/svelte/icons/package";
import Rabbit from "@lucide/svelte/icons/rabbit";
import Spool from "@lucide/svelte/icons/spool";

export interface ProviderStyle {
  icon: Component<{ size?: number; strokeWidth?: number }>;
  color: string;
  label: string;
}

const P: Record<string, ProviderStyle> = {
  npm: { icon: Package, color: "#cb3837", label: "npm" },
  pnpm: { icon: Boxes, color: "#d97706", label: "pnpm" },
  yarn: { icon: Spool, color: "#2c8ebb", label: "Yarn" },
  bun: { icon: Croissant, color: "#3a3a3c", label: "Bun" },
  cargo: { icon: Cog, color: "#b7410e", label: "Cargo" },
  python: { icon: FlaskConical, color: "#3776ab", label: "Python" },
  terraform: { icon: Layers, color: "#7b42bc", label: "Terraform" },
  docker: { icon: Container, color: "#1d63ed", label: "Docker" },
  go: { icon: Rabbit, color: "#007d9c", label: "Go" },
  homebrew: { icon: Beer, color: "#b8781a", label: "Homebrew" },
  java: { icon: Coffee, color: "#5382a1", label: "Java" },
  xcode: { icon: Hammer, color: "#147efb", label: "Xcode" },
  winget: { icon: AppWindow, color: "#0067b8", label: "winget" },
  scoop: { icon: IceCreamCone, color: "#5c6bc0", label: "Scoop" },
  chocolatey: { icon: Candy, color: "#4a6f8a", label: "Chocolatey" },
};

const FALLBACK: Omit<ProviderStyle, "label"> = { icon: Box, color: "#8e8e93" };

export const providerStyle = (id: string): ProviderStyle => P[id] ?? { ...FALLBACK, label: id };
