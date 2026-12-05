/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  // Mark / swatch classes are built at runtime (`ks-mark-delivery-${tag}`), so Tailwind
  // cannot see them in source and would purge them from @layer components.
  safelist: [
    {
      pattern:
        /^ks-(mark-delivery|mark-shape|swatch)-(excited|calm|firm|warm|quiet|urgent|question|stress|aside)$/,
    },
    "ks-mark",
    "ks-silence",
    "ks-legend",
  ],
  theme: {
    extend: {
      fontFamily: {
        sans: [
          '"Plus Jakarta Sans"',
          '"Noto Sans Tamil"',
          '"Noto Sans Devanagari"',
          '"Noto Sans Kannada"',
          '"Noto Sans Malayalam"',
          '"Noto Sans Telugu"',
          '"Tamil Sangam MN"',
          "system-ui",
          "sans-serif",
        ],
      },
      colors: {
        ink: "#0B0B0B",
        surface: "#141414",
        panel: "#1A1A1A",
        elev: "#222222",
        parchment: "#F4F4F5",
        muted: "#8B8B8B",
        line: "#2A2A2A",
        gold: "#FF6B00",
        "gold-soft": "#FF8A33",
        success: "#3DDC97",
        danger: "#FF5C5C",
      },
      boxShadow: {
        glow: "0 0 24px rgba(255, 107, 0, 0.28)",
        card: "0 8px 32px rgba(0, 0, 0, 0.45)",
      },
      borderRadius: {
        card: "12px",
        pill: "999px",
      },
    },
  },
  plugins: [],
};
