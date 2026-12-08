import type { ReactElement } from "react";

export interface AvatarPreset {
  id: string;
  label: string;
  background: string;
  /**
   * The shapes only, on a 64×64 viewBox centred on (32, 32): Avatar draws the round background,
   * so the same drawing serves the card, the menu and the picker.
   */
  draw: () => ReactElement;
}

const WHITE = "#ffffff";

export const AVATAR_PRESETS: readonly AvatarPreset[] = [
  {
    id: "leaf",
    label: "葉子",
    background: "#4f8a5b",
    draw: () => (
      <g fill="none" stroke={WHITE} strokeWidth="3" strokeLinecap="round" strokeLinejoin="round">
        <path d="M32 11c10 6 15 17 12 27-2 8-7 13-12 15-5-2-10-7-12-15-3-10 2-21 12-27z" />
        <path d="M32 21v26" />
      </g>
    ),
  },
  {
    id: "sun",
    label: "太陽",
    background: "#e0a33a",
    draw: () => (
      <g>
        <circle cx="32" cy="32" r="10" fill={WHITE} opacity="0.92" />
        <path
          d="M32 10v7M32 47v7M10 32h7M47 32h7M17 17l5 5M42 42l5 5M47 17l-5 5M22 42l-5 5"
          stroke={WHITE}
          strokeWidth="3.5"
          strokeLinecap="round"
        />
      </g>
    ),
  },
  {
    id: "moon",
    label: "月亮",
    background: "#4a5899",
    draw: () => (
      <g fill={WHITE} opacity="0.92">
        <path d="M36 12a20 20 0 0 0 0 40 26 26 0 0 1 0-40z" />
        <circle cx="47" cy="19" r="2.5" />
        <circle cx="51" cy="33" r="1.8" />
      </g>
    ),
  },
  {
    id: "star",
    label: "星星",
    background: "#a8578c",
    draw: () => (
      <path
        d="M32 12L37 25.1L51 25.8L40.1 34.6L43.8 48.2L32 40.5L20.2 48.2L23.9 34.6L13 25.8L27 25.1Z"
        fill={WHITE}
        opacity="0.92"
      />
    ),
  },
  {
    id: "cloud",
    label: "雲",
    background: "#7fb0d4",
    draw: () => (
      <g fill={WHITE} opacity="0.92">
        <circle cx="23" cy="34" r="9" />
        <circle cx="35" cy="27" r="12" />
        <circle cx="44" cy="35" r="8" />
        <rect x="14" y="34" width="34" height="10" rx="5" />
      </g>
    ),
  },
  {
    id: "wave",
    label: "海浪",
    background: "#2f7d8c",
    draw: () => (
      <g fill="none" stroke={WHITE} strokeWidth="4" strokeLinecap="round" opacity="0.92">
        <path d="M11 26c4-6 10-6 14 0c4 6 10 6 14 0c4-6 10-6 14 0" />
        <path d="M11 38c4-6 10-6 14 0c4 6 10 6 14 0c4-6 10-6 14 0" />
      </g>
    ),
  },
  {
    id: "mountain",
    label: "山",
    background: "#5c6f7d",
    draw: () => (
      <g fill={WHITE}>
        <path d="M6 50L24 20l18 30z" opacity="0.9" />
        <path d="M32 50l13-21 13 21z" opacity="0.65" />
        <circle cx="48" cy="17" r="5" opacity="0.8" />
      </g>
    ),
  },
  {
    id: "book",
    label: "書",
    background: "#7a5aa8",
    draw: () => (
      <g fill="none" stroke={WHITE} strokeWidth="3.5" strokeLinecap="round" strokeLinejoin="round">
        <path d="M32 21c-5-4-11-5-18-4v27c7-1 13 0 18 4 5-4 11-5 18-4V17c-7-1-13 0-18 4z" />
        <path d="M32 21v27" />
      </g>
    ),
  },
  {
    id: "pencil",
    label: "鉛筆",
    background: "#cf7a3d",
    draw: () => (
      <g transform="rotate(45 32 32)" fill={WHITE}>
        <rect x="25" y="12" width="14" height="28" rx="2" opacity="0.92" />
        <path d="M25 40h14l-7 11z" opacity="0.7" />
      </g>
    ),
  },
  {
    id: "apple",
    label: "蘋果",
    background: "#c0453f",
    draw: () => (
      <g fill={WHITE} opacity="0.92">
        <circle cx="26" cy="37" r="12" />
        <circle cx="38" cy="37" r="12" />
        <path d="M32 26v-9" fill="none" stroke={WHITE} strokeWidth="3" strokeLinecap="round" />
        <path d="M32 19c4-5 9-5 12-3-2 4-7 5-12 3z" />
      </g>
    ),
  },
  {
    id: "flower",
    label: "花",
    background: "#d4699a",
    draw: () => (
      <g fill={WHITE} opacity="0.9">
        <circle cx="32" cy="17" r="7" />
        <circle cx="46.3" cy="27.4" r="7" />
        <circle cx="40.8" cy="44.1" r="7" />
        <circle cx="23.2" cy="44.1" r="7" />
        <circle cx="17.7" cy="27.4" r="7" />
        <circle cx="32" cy="32" r="6.5" />
      </g>
    ),
  },
  {
    id: "bird",
    label: "小鳥",
    background: "#3f6f9e",
    draw: () => (
      <g fill={WHITE} opacity="0.92">
        <ellipse cx="29" cy="36" rx="15" ry="10" transform="rotate(-12 29 36)" />
        <circle cx="43" cy="24" r="7.5" />
        <path d="M50 21l10 3-10 4z" />
        <path d="M16 33L4 28l3 12z" />
        <path d="M24 33c6-5 13-4 16 1-6 4-13 3-16-1z" opacity="0.6" />
      </g>
    ),
  },
];

export function presetById(id: string | null | undefined): AvatarPreset | null {
  if (!id) return null;
  return AVATAR_PRESETS.find((preset) => preset.id === id) ?? null;
}
