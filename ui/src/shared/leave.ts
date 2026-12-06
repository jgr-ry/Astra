// Something you dismiss leaves with a gesture instead of a cut: it slides a
// little to the side, fades and folds its height so what is below moves up
// smoothly — and only then is it really removed (`then`). With reduced motion
// (ASTRA's or the system's) it goes at once.

export const LEAVE_MS = 240;

export function reducedMotion(): boolean {
  return document.documentElement.hasAttribute("data-reduced") || matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function leave(els: (Element | null | undefined)[], then: () => void): void {
  const list = els.filter((e): e is HTMLElement => e instanceof HTMLElement && !e.hasAttribute("data-leaving"));
  if (list.length === 0 || reducedMotion()) {
    then();
    return;
  }
  for (const el of list) {
    const box = el.getBoundingClientRect();
    const cs = getComputedStyle(el);
    el.style.height = `${box.height}px`;
    el.style.marginTop = cs.marginTop;
    el.style.marginBottom = cs.marginBottom;
    el.style.overflow = "hidden";
    el.style.pointerEvents = "none";
    // Start from where it is now, then let it go.
    void el.offsetHeight;
    el.style.transition = `height ${LEAVE_MS}ms cubic-bezier(0.4,0,0.2,1), margin ${LEAVE_MS}ms cubic-bezier(0.4,0,0.2,1), padding ${LEAVE_MS}ms cubic-bezier(0.4,0,0.2,1), opacity ${LEAVE_MS * 0.7}ms ease, transform ${LEAVE_MS}ms cubic-bezier(0.4,0,0.2,1), filter ${LEAVE_MS}ms ease`;
    el.setAttribute("data-leaving", "");
    el.style.height = "0px";
    el.style.marginTop = "0px";
    el.style.marginBottom = "0px";
    el.style.paddingTop = "0px";
    el.style.paddingBottom = "0px";
    el.style.opacity = "0";
    el.style.transform = "translateX(28px) scale(0.96)";
    el.style.filter = "blur(1.5px)";
  }
  window.setTimeout(then, LEAVE_MS);
}
