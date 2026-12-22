import { type ClassValue, clsx } from "clsx";
import { extendTailwindMerge } from "tailwind-merge";

const twMerge = extendTailwindMerge({
  extend: {
    classGroups: {
      "font-size": [{ text: ["2xs", "ui", "chat"] }],
      "text-color": [
        {
          text: [
            "fg",
            "fg-2",
            "fg-3",
            "fg-4",
            "iris",
            "iris-strong",
            "glacier",
            "mint",
            "amber",
            "rose",
            "on-accent",
          ],
        },
      ],
      rounded: [{ rounded: ["ctl", "card", "panel"] }],
    },
  },
});

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}
