export interface ModalOptions {
  onclose: () => void;
  canClose?: () => boolean;
}

interface ModalEntry {
  node: HTMLElement;
  getOptions: () => ModalOptions;
}

const FOCUSABLE_SELECTOR = [
  "a[href]",
  "area[href]",
  "button:not([disabled])",
  'input:not([disabled]):not([type="hidden"])',
  "select:not([disabled])",
  "textarea:not([disabled])",
  "summary",
  '[tabindex]:not([tabindex="-1"])',
  '[contenteditable="true"]',
].join(",");

const modalStack: ModalEntry[] = [];

/** True while any modal dialog is open (app shortcuts stay quiet then). */
export function isModalOpen(): boolean {
  return modalStack.length > 0;
}

let scrollLockCount = 0;
let savedBodyOverflow = "";
let savedBodyPaddingRight = "";

function lockBodyScroll() {
  if (typeof document === "undefined") return;
  if (scrollLockCount === 0) {
    const body = document.body;
    savedBodyOverflow = body.style.overflow;
    savedBodyPaddingRight = body.style.paddingRight;
    const scrollbarWidth = window.innerWidth - document.documentElement.clientWidth;
    if (scrollbarWidth > 0) {
      const currentPad = Number.parseFloat(getComputedStyle(body).paddingRight) || 0;
      body.style.paddingRight = `${currentPad + scrollbarWidth}px`;
    }
    body.style.overflow = "hidden";
  }
  scrollLockCount += 1;
}

function unlockBodyScroll() {
  if (typeof document === "undefined" || scrollLockCount === 0) return;
  scrollLockCount -= 1;
  if (scrollLockCount === 0) {
    const body = document.body;
    body.style.overflow = savedBodyOverflow;
    body.style.paddingRight = savedBodyPaddingRight;
  }
}

function isVisible(el: HTMLElement): boolean {
  if (el.closest("[hidden], [inert]")) return false;
  const style = getComputedStyle(el);
  if (style.display === "none" || style.visibility === "hidden") return false;
  if (el.offsetParent === null && style.position !== "fixed") return false;
  return true;
}

function getFocusable(container: HTMLElement): HTMLElement[] {
  const candidates = Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE_SELECTOR));
  return candidates.filter((el) => isVisible(el));
}

function focusInto(node: HTMLElement) {
  const auto = node.querySelector<HTMLElement>("[data-autofocus]");
  if (auto && isVisible(auto) && !auto.hasAttribute("disabled")) {
    auto.focus({ preventScroll: true });
    return;
  }
  const focusables = getFocusable(node);
  if (focusables.length > 0) {
    focusables[0].focus({ preventScroll: true });
    return;
  }
  node.focus({ preventScroll: true });
}

function isTopmost(entry: ModalEntry): boolean {
  return modalStack.length > 0 && modalStack[modalStack.length - 1] === entry;
}

/**
 * Svelte action for accessible modal sheets:
 * - Ref-counted body scroll lock (safe for stacked dialogs)
 * - Topmost-only Escape handling (respects `canClose`)
 * - Focus trapping (Tab / Shift+Tab + focusin guard)
 * - Initial focus into dialog and restoration to previous element on close
 */
export function modal(node: HTMLElement, initialOptions: ModalOptions) {
  let options = initialOptions;
  let destroyed = false;

  if (!node.hasAttribute("tabindex")) {
    node.setAttribute("tabindex", "-1");
  }

  const previousFocus =
    typeof document !== "undefined" && document.activeElement instanceof HTMLElement
      ? document.activeElement
      : null;

  const entry: ModalEntry = {
    node,
    getOptions: () => options,
  };

  modalStack.push(entry);
  lockBodyScroll();

  const rafId =
    typeof requestAnimationFrame !== "undefined"
      ? requestAnimationFrame(() => {
          if (destroyed || !isTopmost(entry)) return;
          const active = document.activeElement;
          if (!active || !node.contains(active)) {
            focusInto(node);
          }
        })
      : 0;

  function onKeyDown(e: KeyboardEvent) {
    if (!isTopmost(entry)) return;

    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      const allowed = options.canClose ? options.canClose() : true;
      if (allowed) options.onclose();
      return;
    }

    if (e.key === "Tab") {
      const focusables = getFocusable(node);
      if (focusables.length === 0) {
        e.preventDefault();
        node.focus({ preventScroll: true });
        return;
      }

      const first = focusables[0];
      const last = focusables[focusables.length - 1];
      const active = document.activeElement instanceof HTMLElement ? document.activeElement : null;

      if (e.shiftKey) {
        if (!active || active === first || active === node || !node.contains(active)) {
          e.preventDefault();
          last.focus();
        }
      } else {
        if (!active || active === last || !node.contains(active)) {
          e.preventDefault();
          first.focus();
        }
      }
    }
  }

  function onFocusIn(e: FocusEvent) {
    if (!isTopmost(entry)) return;
    const target = e.target;
    if (target instanceof Node && !node.contains(target)) {
      focusInto(node);
    }
  }

  window.addEventListener("keydown", onKeyDown, true);
  document.addEventListener("focusin", onFocusIn, true);

  return {
    update(next: ModalOptions) {
      options = next;
    },
    destroy() {
      destroyed = true;
      if (rafId && typeof cancelAnimationFrame !== "undefined") {
        cancelAnimationFrame(rafId);
      }
      window.removeEventListener("keydown", onKeyDown, true);
      document.removeEventListener("focusin", onFocusIn, true);

      const idx = modalStack.lastIndexOf(entry);
      if (idx !== -1) modalStack.splice(idx, 1);

      unlockBodyScroll();

      if (previousFocus && previousFocus.isConnected) {
        previousFocus.focus({ preventScroll: true });
      } else if (modalStack.length > 0) {
        focusInto(modalStack[modalStack.length - 1].node);
      }
    },
  };
}

/**
 * Svelte action for modal backdrops: closes only when both pointerdown and click
 * happen directly on the backdrop element (preventing accidental closes while
 * dragging text selections outside the sheet) and `canClose` allows it.
 */
export function backdropClose(node: HTMLElement, initialOptions: ModalOptions) {
  let options = initialOptions;
  let armed = false;

  function onPointerDown(e: PointerEvent) {
    armed = e.target === node;
  }

  function onClick(e: MouseEvent) {
    const shouldClose = armed && e.target === node;
    armed = false;
    if (!shouldClose) return;
    const allowed = options.canClose ? options.canClose() : true;
    if (allowed) options.onclose();
  }

  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("click", onClick);

  return {
    update(next: ModalOptions) {
      options = next;
    },
    destroy() {
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("click", onClick);
    },
  };
}
