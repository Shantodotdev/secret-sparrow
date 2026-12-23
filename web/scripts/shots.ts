/*
 * Screenshots of routes and scenarios at the sizes in docs/DESIGN.md, with a layout and contrast
 * check of each. Run with Node, which has the globally installed Playwright, against a mock dev
 * server:
 *
 *   node web/scripts/shots.ts /gallery "/?scenario=locked" --sizes 1024x700,1440x900 --scales 1
 *
 * Options: --base URL, --sizes WxH,..., --scales 1,1.5, --keep-dialogs, --press KEYS (pressed
 * before the screenshot, such as Control+k).
 */
import { execFileSync } from "node:child_process";
import { mkdirSync } from "node:fs";
import { createRequire } from "node:module";
import { join } from "node:path";

const globalRoot = execFileSync("npm", ["root", "-g"], { encoding: "utf8" }).trim();
const { chromium } = createRequire(join(globalRoot, "/"))("playwright");

const ALL_SIZES = "1024x700,1280x720,1366x768,1440x900,1920x1080,2560x1440";

const args = process.argv.slice(2);
function option(name: string, fallback: string): string {
  const at = args.indexOf(`--${name}`);
  return at === -1 ? fallback : args.splice(at, 2)[1]!;
}
function flag(name: string): boolean {
  const at = args.indexOf(`--${name}`);
  if (at !== -1) args.splice(at, 1);
  return at !== -1;
}

const base = option("base", "http://127.0.0.1:5199");
const sizes = option("sizes", ALL_SIZES)
  .split(",")
  .map((size) => size.split("x").map(Number) as [number, number]);
const scales = option("scales", "1,1.5").split(",").map(Number);
const press = option("press", "");
const keepDialogs = flag("keep-dialogs");
const routes = args.length > 0 ? args : ["/"];
const folder = new URL("../shots/", import.meta.url).pathname;
mkdirSync(folder, { recursive: true });

/** Runs in the page. Returns one line per problem. */
function inspect(): string[] {
  const problems: string[] = [];
  const root = document.documentElement;
  if (root.scrollWidth > root.clientWidth) problems.push("horizontal overflow of the document");

  const describe = (element: Element) =>
    `<${element.tagName.toLowerCase()}> "${(element.getAttribute("aria-label") ?? element.textContent ?? "").trim().slice(0, 40)}"`;
  const visible = (element: Element) => {
    const rect = element.getBoundingClientRect();
    const style = getComputedStyle(element);
    return (
      rect.width > 1 &&
      rect.height > 1 &&
      style.visibility !== "hidden" &&
      !element.closest("[inert]")
    );
  };

  // Behind a dialog, only the dialog counts.
  const dialog = [...document.querySelectorAll("[role=dialog]")].filter(visible).at(-1);
  const scope: Element = dialog ?? document.body;
  const elements = [...scope.querySelectorAll<HTMLElement>("*")].filter(visible);

  // Any color syntax to RGBA, by painting it.
  const canvas = new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true })!;
  const rgba = (color: string): number[] => {
    canvas.clearRect(0, 0, 1, 1);
    canvas.fillStyle = color;
    canvas.fillRect(0, 0, 1, 1);
    const [r, g, b, a] = canvas.getImageData(0, 0, 1, 1).data;
    return [r!, g!, b!, a! / 255];
  };
  const over = (top: number[], under: number[]) =>
    [0, 1, 2].map((i) => top[i]! * top[3]! + under[i]! * (1 - top[3]!));
  const backgroundOf = (element: Element): number[] => {
    const layers: number[][] = [];
    for (let at: Element | null = element; at; at = at.parentElement) {
      const color = rgba(getComputedStyle(at).backgroundColor);
      if (color[3]! > 0) layers.push(color);
      if (color[3] === 1) break;
    }
    return layers.reverse().reduce((under, top) => over(top, under), [8, 9, 11]);
  };
  const luminance = (color: number[]) => {
    const [r, g, b] = color.map((value) => {
      const c = value / 255;
      return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
  };

  for (const element of elements) {
    const own = [...element.childNodes].some(
      (node) => node.nodeType === 3 && node.textContent!.trim(),
    );
    if (!own || element.closest(".sr-only, :disabled, [aria-hidden=true], option")) continue;
    const style = getComputedStyle(element);

    const clipsX = style.overflowX === "hidden" || style.overflowX === "clip";
    if (
      clipsX &&
      element.scrollWidth > element.clientWidth + 1 &&
      style.textOverflow !== "ellipsis"
    ) {
      problems.push(`text clipped without ellipsis: ${describe(element)}`);
    }

    const background = backgroundOf(element);
    const text = over(rgba(style.color), background);
    const [light, dark] = [luminance(text), luminance(background)].sort((a, b) => b - a);
    const ratio = (light! + 0.05) / (dark! + 0.05);
    const large = parseFloat(style.fontSize) >= 24;
    if (ratio < (large ? 3 : 4.5)) {
      problems.push(`contrast ${ratio.toFixed(2)}: ${describe(element)}`);
    }
  }

  const controls = elements.filter((element) => element.matches("button, a[href]"));
  const boxes = controls.map((element) => {
    // What is scrolled out of view cannot overlap anything.
    let { left, top, right, bottom } = element.getBoundingClientRect();
    for (let at = element.parentElement; at; at = at.parentElement) {
      if (getComputedStyle(at).overflow === "visible") continue;
      const clip = at.getBoundingClientRect();
      [left, top] = [Math.max(left, clip.left), Math.max(top, clip.top)];
      [right, bottom] = [Math.min(right, clip.right), Math.min(bottom, clip.bottom)];
    }
    return { element, left, top, right, bottom };
  });
  boxes.forEach((a, index) => {
    for (const b of boxes.slice(index + 1)) {
      const width = Math.min(a.right, b.right) - Math.max(a.left, b.left);
      const height = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
      if (width <= 1.5 || height <= 1.5) continue;
      if (a.element.contains(b.element) || b.element.contains(a.element)) continue;
      // A list row's own target lies under its action buttons on purpose.
      if (a.element.hasAttribute("data-row") || b.element.hasAttribute("data-row")) continue;
      if (a.element.closest("[popover]") !== b.element.closest("[popover]")) continue;
      problems.push(`overlap: ${describe(a.element)} and ${describe(b.element)}`);
    }
  });

  return [...new Set(problems)];
}

const browser = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium" });

async function shoot(route: string, [width, height]: [number, number], scale: number) {
  const context = await browser.newContext({
    viewport: { width: Math.round(width / scale), height: Math.round(height / scale) },
    deviceScaleFactor: scale,
    reducedMotion: "reduce",
  });
  const page = await context.newPage();
  const errors: string[] = [];
  page.on("console", (message: { type(): string; text(): string }) => {
    if (message.type() === "error") errors.push(`console: ${message.text()}`);
  });
  page.on("pageerror", (error: Error) => errors.push(`page error: ${error.message}`));

  const url = new URL(route, base);
  if (!url.searchParams.has("scenario")) url.searchParams.set("scenario", "normal");
  await page.goto(url.href, { waitUntil: "networkidle" });
  // The first answer of the agent draws the first screen.
  await page
    .locator("#root > *")
    .first()
    .waitFor({ timeout: 15_000 })
    .catch(() => errors.push("nothing was drawn"));
  await page.waitForTimeout(350);
  // The approval dialog opens over every screen while requests wait.
  if (!keepDialogs && (await page.getByRole("dialog").count()) > 0) {
    await page.keyboard.press("Escape");
    await page.waitForTimeout(300);
  }
  for (const key of press.split(" ").filter(Boolean)) {
    await page.keyboard.press(key);
    await page.waitForTimeout(250);
  }

  const name = `${route.replaceAll(/[^a-z0-9]+/gi, "-").replace(/^-|-$/g, "") || "home"}${press ? `-${press.replaceAll(/[^a-z0-9]+/gi, "-")}` : ""}-${width}x${height}@${scale}`;
  await page.screenshot({ path: join(folder, `${name}.png`) });
  const problems = [...((await page.evaluate(inspect)) as string[]), ...errors];
  await context.close();

  return { name, problems };
}

const jobs = routes.flatMap((route) =>
  sizes.flatMap((size) => scales.map((scale) => () => shoot(route, size, scale))),
);
let next = 0;
let failed = 0;
await Promise.all(
  Array.from({ length: 4 }, async () => {
    while (next < jobs.length) {
      const { name, problems } = await jobs[next++]!();
      if (problems.length === 0) continue;
      failed += 1;
      console.log(`${name}\n  ${problems.slice(0, 12).join("\n  ")}`);
    }
  }),
);
await browser.close();
console.log(`${jobs.length} screenshots in ${folder}, ${failed} with findings`);
