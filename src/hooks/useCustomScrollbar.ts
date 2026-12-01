import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { clamp } from "../format";

/** WKWebView's native scrollbar is unusable, so the scroll area carries a
 *  4px bar positioned from its own scroll offsets. */
export function useCustomScrollbar(view: string, activeSection: string | null) {
  const contentRef = useRef<HTMLElement>(null);
  const trackRef = useRef<HTMLDivElement>(null);
  const thumbRef = useRef<HTMLDivElement>(null);
  const dragRef = useRef<{ startY: number; startScroll: number } | null>(null);

  const syncScrollbar = useCallback(() => {
    const content = contentRef.current;
    const track = trackRef.current;
    const thumb = thumbRef.current;
    if (!content || !track || !thumb) return;
    const { scrollTop, scrollHeight, clientHeight } = content;
    const overflow = scrollHeight - clientHeight;
    track.style.display = overflow > 1 ? "" : "none";
    if (overflow <= 1) return;
    const height = Math.max(18, (clientHeight / scrollHeight) * clientHeight);
    const travel = clientHeight - height;
    thumb.style.height = `${height}px`;
    thumb.style.transform = `translateY(${travel > 0 ? (scrollTop / overflow) * travel : 0}px)`;
  }, []);

  // Re-sync after every render: filtering and inventory polls change the
  // scrollable height without necessarily changing the element's own box.
  useLayoutEffect(syncScrollbar);

  // Switching view or section starts at the top of the newly shown content.
  useLayoutEffect(() => {
    if (contentRef.current) contentRef.current.scrollTop = 0;
  }, [view, activeSection]);

  useEffect(() => {
    const content = contentRef.current;
    if (!content) return;
    content.addEventListener("scroll", syncScrollbar, { passive: true });
    const observer = new ResizeObserver(syncScrollbar);
    observer.observe(content);
    window.addEventListener("resize", syncScrollbar);
    return () => {
      content.removeEventListener("scroll", syncScrollbar);
      observer.disconnect();
      window.removeEventListener("resize", syncScrollbar);
    };
  }, [syncScrollbar]);

  const onThumbPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    dragRef.current = {
      startY: event.clientY,
      startScroll: contentRef.current?.scrollTop ?? 0,
    };
  };

  const onThumbPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    const content = contentRef.current;
    const track = trackRef.current;
    const thumb = thumbRef.current;
    if (!drag || !content || !track || !thumb) return;
    const overflow = content.scrollHeight - content.clientHeight;
    const travel = track.clientHeight - thumb.offsetHeight;
    if (overflow <= 0 || travel <= 0) return;
    content.scrollTop = drag.startScroll + ((event.clientY - drag.startY) / travel) * overflow;
  };

  const onThumbPointerUp = (event: ReactPointerEvent<HTMLDivElement>) => {
    dragRef.current = null;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) {
      event.currentTarget.releasePointerCapture(event.pointerId);
    }
  };

  const onTrackPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.target === thumbRef.current) return;
    const content = contentRef.current;
    const track = trackRef.current;
    const thumb = thumbRef.current;
    if (!content || !track || !thumb) return;
    const overflow = content.scrollHeight - content.clientHeight;
    const travel = track.clientHeight - thumb.offsetHeight;
    if (overflow <= 0 || travel <= 0) return;
    const rect = track.getBoundingClientRect();
    const ratio = (event.clientY - rect.top - thumb.offsetHeight / 2) / travel;
    content.scrollTop = clamp(ratio, 0, 1) * overflow;
  };

  return {
    contentRef,
    syncScrollbar,
    // The custom bar is decorative; the scrollable content itself is the
    // keyboard-accessible, labelled region (arrow/Page keys scroll it).
    contentProps: {
      role: "region" as const,
      tabIndex: 0,
      "aria-label": `${view} content${activeSection ? ` · ${activeSection}` : ""}`,
    },
    trackProps: { ref: trackRef, onPointerDown: onTrackPointerDown, "aria-hidden": true },
    thumbProps: {
      ref: thumbRef,
      "aria-hidden": true,
      onPointerDown: onThumbPointerDown,
      onPointerMove: onThumbPointerMove,
      onPointerUp: onThumbPointerUp,
      onPointerCancel: onThumbPointerUp,
    },
  };
}
