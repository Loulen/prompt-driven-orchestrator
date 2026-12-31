import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
export default { plugins: [react(), tailwindcss()], base: "./", build: { outDir: process.env.OUT, emptyOutDir: true, reportCompressedSize: false, rolldownOptions: { input: "proto771.html" } } };
