import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import type { Frame } from "../api";
import { FrameView } from "./FrameView";

const SVG = "http://www.w3.org/2000/svg";
/** Sharp enough for a coding agent to read the small print. */
const DENSITY = 2;

const styles = () => [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules]).map((rule) => rule.cssText).join("\n");

/**
 * The frame as a PNG, drawn by the same component that shows it on screen: its page
 * and styles go into an SVG, which the browser can paint on a canvas.
 */
async function picture(frame: Frame): Promise<Blob> {
  const holder = document.createElement("div");
  holder.className = "font-sans";
  holder.style.cssText = "position:fixed;left:-10000px;top:0;width:max-content;line-height:1.5";
  document.body.append(holder);
  const root = createRoot(holder);
  try {
    flushSync(() => root.render(<FrameView frame={frame} scale={1} />));
    const { width, height } = holder.getBoundingClientRect();
    const svg = document.createElementNS(SVG, "svg");
    svg.setAttribute("width", String(Math.ceil(width)));
    svg.setAttribute("height", String(Math.ceil(height)));
    const style = document.createElementNS(SVG, "style");
    style.textContent = styles();
    const body = document.createElementNS(SVG, "foreignObject");
    body.setAttribute("width", "100%");
    body.setAttribute("height", "100%");
    const copy = holder.cloneNode(true) as HTMLElement;
    copy.style.position = "static";
    body.append(copy);
    svg.append(style, body);

    const image = new Image();
    image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(svg))}`;
    await image.decode();
    const canvas = document.createElement("canvas");
    canvas.width = Math.ceil(width) * DENSITY;
    canvas.height = Math.ceil(height) * DENSITY;
    const paint = canvas.getContext("2d")!;
    paint.fillStyle = "#fff";
    paint.fillRect(0, 0, canvas.width, canvas.height);
    paint.drawImage(image, 0, 0, canvas.width, canvas.height);
    return await new Promise((done, fail) => canvas.toBlob((png) => (png ? done(png) : fail(new Error("No picture came out."))), "image/png"));
  } finally {
    root.unmount();
    holder.remove();
  }
}

/** Every frame that could be drawn. One that could not is left out: its exact words are sent anyway. */
export async function pictures(frames: Frame[]): Promise<{ key: string; png: number[] }[]> {
  const drawn: { key: string; png: number[] }[] = [];
  for (const frame of frames) {
    try {
      drawn.push({ key: frame.key, png: [...new Uint8Array(await (await picture(frame)).arrayBuffer())] });
    } catch (e) {
      console.error(`“${frame.name}” could not be drawn`, e);
    }
  }
  return drawn;
}
