import { defineConfig, presetWind3, transformerDirectives } from "unocss";

export default defineConfig({
  presets: [presetWind3()],
  transformers: [transformerDirectives()],
  theme: {
    colors: {
      // Warm cream paper + Christmas accents (see styles.css).
      paper: "#f7ecd7",
      card: "#fffaf0",
      ink: "#44322a",
      berry: "#b8372f",
      holly: "#2f6b46",
      gold: "#cf9a37",
    },
  },
  shortcuts: {
    card: "bg-[#fffaf0] border border-[#e4d2b3] rounded-[14px] p-3.5 shadow-[0_1px_2px_rgba(120,88,56,0.07)]",
    lbl: "text-[12.5px] text-[#7d6853] flex items-center justify-between",
    chip: "bg-[#fdf5e6] border border-[#e4d2b3] rounded-full px-3 py-1.5 flex items-center gap-2",
    tile: "bg-[#fdf5e6] border border-[#e4d2b3] rounded-[12px] p-3 flex items-center gap-3 transition-colors hover:bg-[#f9ead1] select-none",
    seg: "flex bg-[#efe1c7] rounded-full p-0.5 gap-0.5",
    "seg-btn":
      "flex-1 text-[12px] py-1.5 rounded-full text-[#8a7458] transition-colors hover:text-[#5d4a38]",
    "seg-btn-on": "bg-[#b8372f] text-[#fff6e6] font-600 shadow-[0_1px_3px_rgba(142,38,32,0.28)]",
    btn: "flex items-center justify-center gap-2 rounded-[12px] border border-[#e4d2b3] transition-colors select-none",
  },
});
