import {
  Axe, ChefHat, Crosshair, Dumbbell, Feather, Fish, Flame, Footprints, Gem, Hammer, Heart, Home, Leaf,
  Orbit, PawPrint, Pickaxe, Sailboat, Shield, Skull, Sparkles, Sprout, Star, Sword, VenetianMask, WandSparkles,
  type LucideIcon,
} from "lucide-react";
import type { HiscoreSkill } from "./api";

const ICONS: Record<string, LucideIcon> = {
  Attack: Sword, Defence: Shield, Strength: Dumbbell, Hitpoints: Heart, Ranged: Crosshair, Prayer: Sparkles,
  Magic: WandSparkles, Cooking: ChefHat, Woodcutting: Axe, Fletching: Feather, Fishing: Fish, Firemaking: Flame,
  Crafting: Gem, Smithing: Hammer, Mining: Pickaxe, Herblore: Leaf, Agility: Footprints, Thieving: VenetianMask,
  Slayer: Skull, Farming: Sprout, Runecraft: Orbit, Runecrafting: Orbit, Hunter: PawPrint, Construction: Home,
  Sailing: Sailboat,
};

export function SkillIcon({ name, size = 18 }: { name: string; size?: number }) {
  const Icon = ICONS[name] ?? Star;
  return <Icon size={size} strokeWidth={1.8} />;
}

export function fmtXp(n: number): string {
  if (n < 0) return "–";
  if (n >= 1e9) return (n / 1e9).toFixed(2).replace(/\.?0+$/, "") + "B";
  if (n >= 1e6) return (n / 1e6).toFixed(n >= 1e8 ? 0 : 1).replace(/\.0$/, "") + "M";
  if (n >= 1e3) return (n / 1e3).toFixed(1).replace(/\.0$/, "") + "K";
  return String(n);
}

export function fmtNum(n: number): string {
  return n < 0 ? "–" : n.toLocaleString("en-GB");
}

/** OSRS combat level formula. */
export function combatLevel(skills: HiscoreSkill[]): number {
  const lv = (n: string) => Math.max(1, skills.find((s) => s.name === n)?.level ?? 1);
  const hp = skills.find((s) => s.name === "Hitpoints")?.level ?? 10;
  const base = 0.25 * (lv("Defence") + Math.max(10, hp) + Math.floor(lv("Prayer") / 2));
  const melee = 0.325 * (lv("Attack") + lv("Strength"));
  const range = 0.325 * Math.floor(lv("Ranged") * 1.5);
  const mage = 0.325 * Math.floor(lv("Magic") * 1.5);
  return Math.floor(base + Math.max(melee, range, mage));
}
