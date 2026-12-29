// Login-page island: the avatar builder (React). The server renders the form
// with plain hidden avatar inputs inside #avatar-builder; this swaps them for
// the interactive builder, which renders its own hidden inputs.
import { createRoot } from "react-dom/client";
import AvatarBuilder from "@/components/avatar/AvatarBuilder";

const mount = () => {
  const el = document.getElementById("avatar-builder");
  if (!el) return;
  el.replaceChildren();
  el.style.minHeight = "";
  createRoot(el).render(<AvatarBuilder />);
};

if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", mount);
else mount();
