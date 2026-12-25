// Each Settings page's tile: a colour and a glyph (SVG paths in a 24×24 box,
// drawn white on the colour), as in the sidebar, the page's header and the
// search's results. No two pages of one section share a colour.

import type { PageId } from "./meta";

export interface PageLook {
  color: string;
  icon: string;
}

export const PAGE_LOOK: Record<PageId | "about", PageLook> = {
  home: { color: "#5e5ce6", icon: "M4.5 11.2 12 4.8l7.5 6.4M6.8 9.6v9.6h10.4V9.6M10.2 19.2v-4.7h3.6v4.7" },
  general: { color: "#8e8e93", icon: "M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7ZM11 3h2l.5 2.6 1.9.8 2.2-1.5 1.4 1.4-1.5 2.2.8 1.9L21 11v2l-2.6.5-.8 1.9 1.5 2.2-1.4 1.4-2.2-1.5-1.9.8L13 21h-2l-.5-2.6-1.9-.8-2.2 1.5-1.4-1.4 1.5-2.2-.8-1.9L3 13v-2l2.6-.5.8-1.9-1.5-2.2 1.4-1.4 2.2 1.5 1.9-.8Z" },
  features: { color: "#30b158", icon: "M8 4.5h8a3.5 3.5 0 0 1 0 7H8a3.5 3.5 0 0 1 0-7ZM16 8h.01M8 12.5h8a3.5 3.5 0 0 1 0 7H8a3.5 3.5 0 0 1 0-7ZM8 16h.01" },
  drop: { color: "#2c2c2e", icon: "M4 5.5h16v13H4ZM8.5 5.5h7v1.8a1.7 1.7 0 0 1-1.7 1.7h-3.6a1.7 1.7 0 0 1-1.7-1.7Z" },
  panel: { color: "#0a84ff", icon: "M5 5.5h14v13H5ZM5 9.5h14M8.5 13h7M8.5 15.5h4" },
  files: { color: "#3f8cff", icon: "M4 13.5V17a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-3.5h-4.5l-1.5 2h-4l-1.5-2ZM12 4v7M9 8.2l3 3 3-3" },
  today: { color: "#ff9f0a", icon: "M5 6.5h14v13H5ZM5 10.5h14M9 4v4M15 4v4M8.5 14h2M13.5 14h2M8.5 17h2" },
  appearance: { color: "#bf5af2", icon: "M12 3a9 9 0 1 0 0 18V3Z M12 3a9 9 0 0 1 0 18" },
  personality: { color: "#40a8f5", icon: "M12 7c4.2 0 7.3 2.8 7.3 6.6 0 3.7-3.1 6.4-7.3 6.4s-7.3-2.7-7.3-6.4C4.7 9.8 7.8 7 12 7ZM12 7c0-1.8.6-3.1 1.9-4.1M9.6 12.6v1.2M14.4 12.6v1.2M10.6 16.3a2 2 0 0 0 2.8 0" },
  notifications: { color: "#ff453a", icon: "M12 4a5 5 0 0 0-5 5v3.5L5.5 15h13L17 12.5V9a5 5 0 0 0-5-5Zm-2 13a2 2 0 0 0 4 0" },
  sounds: { color: "#ff2d6f", icon: "M5 9.5h3l4-3.5v12l-4-3.5H5ZM15.5 9a4 4 0 0 1 0 6M18 6.5a7.5 7.5 0 0 1 0 11" },
  ai: { color: "#7a5af8", icon: "M12 3l1.8 5.2L19 10l-5.2 1.8L12 17l-1.8-5.2L5 10l5.2-1.8ZM18.5 15l.8 2.2 2.2.8-2.2.8-.8 2.2-.8-2.2-2.2-.8 2.2-.8Z" },
  claude: { color: "#f2780c", icon: "M5 7l4 5-4 5M11 17h8" },
  dictation: { color: "#ff5e7e", icon: "M12 3.5a2.5 2.5 0 0 1 2.5 2.5v5.5a2.5 2.5 0 0 1-5 0V6A2.5 2.5 0 0 1 12 3.5ZM6.5 11a5.5 5.5 0 0 0 11 0M12 16.5v4M9 20.5h6" },
  automations: { color: "#e0a000", icon: "M13 3 5 13.5h6L10 21l8-10.5h-6Z" },
  integrations: { color: "#30b0c7", icon: "M9.5 14.5l5-5M8 11l-2 2a3.2 3.2 0 0 0 4.5 4.5l2-2M16 13l2-2a3.2 3.2 0 0 0-4.5-4.5l-2 2" },
  phone: { color: "#34c759", icon: "M8 3.5h8a1.5 1.5 0 0 1 1.5 1.5v14a1.5 1.5 0 0 1-1.5 1.5H8A1.5 1.5 0 0 1 6.5 19V5A1.5 1.5 0 0 1 8 3.5ZM10.5 17.5h3" },
  apple: { color: "#5e5ce6", icon: "M4.5 15v-2.5a7.5 7.5 0 0 1 15 0V15M4.5 14.5h2.2a.8.8 0 0 1 .8.8v3.4a.8.8 0 0 1-.8.8H5.5a1 1 0 0 1-1-1ZM19.5 14.5h-2.2a.8.8 0 0 0-.8.8v3.4a.8.8 0 0 0 .8.8h1.2a1 1 0 0 0 1-1Z" },
  smartHome: { color: "#ff9f0a", icon: "M4 11.5 12 4.5l8 7M6.5 9.5V19.5h11V9.5M10 19.5v-5h4v5" },
  shortcuts: { color: "#8e8e93", icon: "M4 7h16v10H4ZM7 10h1M10 10h1M13 10h1M16 10h1M8 14h8" },
  accessibility: { color: "#0a84ff", icon: "M12 3.5a1.6 1.6 0 1 1 0 3.2 1.6 1.6 0 0 1 0-3.2ZM5 8.5l5 1v4l-2 6M19 8.5l-5 1v4l2 6M10 9.5h4" },
  system: { color: "#30d158", icon: "M5 8h11.5a1.5 1.5 0 0 1 1.5 1.5v5a1.5 1.5 0 0 1-1.5 1.5H5a1.5 1.5 0 0 1-1.5-1.5v-5A1.5 1.5 0 0 1 5 8ZM20.5 10.5v3M6.5 11v2M9.5 11v2" },
  privacy: { color: "#3478f6", icon: "M12 3l7 3v5c0 4.5-3 8-7 10-4-2-7-5.5-7-10V6Z" },
  backups: { color: "#af52de", icon: "M12 4a8 8 0 1 0 8 8M20 4v5h-5M12 8v4l3 2" },
  updates: { color: "#5ac8fa", icon: "M12 4v10.5M7.5 10l4.5 4.5 4.5-4.5M5 19.5h14" },
  developer: { color: "#636366", icon: "M9 8l-4 4 4 4M15 8l4 4-4 4" },
  about: { color: "#8e8e93", icon: "M12 10.5v6M12 7.2v.3M12 3a9 9 0 1 1 0 18 9 9 0 0 1 0-18Z" },
};
