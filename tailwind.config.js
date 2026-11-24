/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      fontFamily: {
        sans: ['"Noto Sans Tamil"', '"Tamil Sangam MN"', "system-ui", "sans-serif"],
      },
      colors: {
        ink: "#12130f",
        parchment: "#f4f0e6",
        gold: "#d6a15c",
      },
    },
  },
  plugins: [],
};
