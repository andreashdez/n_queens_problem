#!/usr/bin/env node
// Opens the page that `trunk build` wrote to target/web in headless Chrome, runs the
// solver, and checks the solution it saves. This catches what compiles but fails in a
// browser. Needs Node 22 and Chrome; set CHROME if Chrome is somewhere unusual.

import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync } from "node:fs";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { basename, extname, join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const TIMEOUT = 60_000;
const PAGE = fileURLToPath(new URL("../target/web/", import.meta.url));
const TYPES = {
    ".html": "text/html",
    ".js": "text/javascript",
    ".svg": "image/svg+xml",
    ".wasm": "application/wasm",
};
const CHROME = [
    process.env.CHROME,
    "/usr/bin/google-chrome",
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
].find((path) => path && existsSync(path));

/** Serves the page's files, which all sit in one directory. */
async function serve() {
    const server = createServer(async (request, response) => {
        const name = basename(new URL(request.url, "http://localhost").pathname) || "index.html";
        try {
            const body = await readFile(join(PAGE, name));
            response.writeHead(200, { "Content-Type": TYPES[extname(name)] }).end(body);
        } catch {
            response.writeHead(404).end();
        }
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    return server;
}

/** The address of the DevTools server that Chrome prints once it is up. */
function devtools(chrome) {
    return new Promise((resolve, reject) => {
        let output = "";
        chrome.stderr.on("data", (data) => {
            output += data;
            const address = output.match(/DevTools listening on ws:\/\/([^/]+)/)?.[1];
            if (address) resolve(address);
        });
        chrome.on("error", reject);
        chrome.on("exit", () => reject(new Error(`Chrome did not start:\n${output}`)));
    });
}

/** Connects to Chrome's open tab. `problems` collects the errors its page reports. */
async function connect(address) {
    const targets = await (await fetch(`http://${address}/json/list`)).json();
    const tab = targets.find((target) => target.type === "page");
    const socket = new WebSocket(tab.webSocketDebuggerUrl);
    await once(socket, "open");
    const replies = new Map();
    const problems = [];
    socket.addEventListener("message", ({ data }) => {
        const { id, method, params, result, error } = JSON.parse(data);
        if (id) {
            const { resolve, reject } = replies.get(id);
            replies.delete(id);
            if (error) reject(new Error(error.message));
            else resolve(result);
        } else if (method === "Runtime.exceptionThrown") {
            const { text, exception } = params.exceptionDetails;
            problems.push(exception?.description ?? text);
        } else if (method === "Runtime.consoleAPICalled" && params.type === "error") {
            problems.push(params.args.map((arg) => arg.value ?? arg.description).join(" "));
        }
    });
    let next = 1;
    const send = (method, params = {}) =>
        new Promise((resolve, reject) => {
            replies.set(next, { resolve, reject });
            socket.send(JSON.stringify({ id: next, method, params }));
            next += 1;
        });
    return { send, problems };
}

/** Whether no two queens share a row or a diagonal; there is one per column. */
function solves(rows) {
    const unique = (values) => new Set(values).size === rows.length;
    return (
        rows.length > 0 &&
        unique(rows) &&
        unique(rows.map((row, column) => row + column)) &&
        unique(rows.map((row, column) => row - column))
    );
}

async function test({ send, problems }, url) {
    const deadline = Date.now() + TIMEOUT;
    /** Calls `attempt` until it returns something; an error on the page ends the wait. */
    const until = async (what, attempt) => {
        while (true) {
            const value = await attempt();
            if (problems.length > 0) throw new Error(`the page failed:\n${problems.join("\n")}`);
            if (value) return value;
            if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`);
            await sleep(200);
        }
    };
    const saved = async (file) => {
        const expression = `localStorage.getItem("n_queens_problem_gpui/${file}")`;
        const { result } = await send("Runtime.evaluate", { expression });
        return result.value && JSON.parse(result.value);
    };
    const click = async () => {
        const at = { x: 5, y: 5, button: "left", clickCount: 1 };
        await send("Input.dispatchMouseEvent", { type: "mousePressed", ...at });
        await send("Input.dispatchMouseEvent", { type: "mouseReleased", ...at });
    };
    const press = async (text, code) => {
        const key = { key: text, code, windowsVirtualKeyCode: text.charCodeAt(0) };
        await send("Input.dispatchKeyEvent", { type: "keyDown", text, ...key });
        await send("Input.dispatchKeyEvent", { type: "keyUp", ...key });
    };
    const screenshot = async () => (await send("Page.captureScreenshot")).data;

    await send("Runtime.enable");
    await send("Page.navigate", { url });
    // Full speed is safe to choose again, so try until the app is up and saves it.
    await until("the app to start", async () => {
        await click();
        await press("4", "Digit4");
        return (await saved("settings.json"))?.speed === "max";
    });
    const before = await screenshot();
    await press(" ", "Space");
    const run = await until("the run to end", async () => (await saved("history.json"))?.runs[0]);
    if (run.stop_reason !== "solved" || !solves(run.positions)) {
        throw new Error(`the run did not solve the board: ${JSON.stringify(run)}`);
    }
    await until("the solution to be drawn", async () => (await screenshot()) !== before);
    const size = run.positions.length;
    console.log(`Solved ${size}×${size} in ${run.iteration} epochs.`);
}

if (!CHROME) throw new Error("Chrome not found; set CHROME to its executable");
if (!existsSync(PAGE)) throw new Error("no page; run `trunk build --release` in crates/gpui");

const profile = await mkdtemp(join(tmpdir(), "n-queens-web-"));
const server = await serve();
const chrome = spawn(CHROME, [
    "--headless=new",
    "--remote-debugging-port=0",
    `--user-data-dir=${profile}`,
    "--window-size=1280,900",
    "--no-first-run",
    // CI machines have no GPU, and Chrome asks before drawing WebGL without one.
    "--enable-unsafe-swiftshader",
    "about:blank",
]);
try {
    const tab = await connect(await devtools(chrome));
    await test(tab, `http://127.0.0.1:${server.address().port}/`);
} catch (error) {
    console.error(`error: ${error.message}`);
    process.exitCode = 1;
} finally {
    if (chrome.exitCode === null && chrome.kill()) await once(chrome, "exit");
    server.closeAllConnections();
    server.close();
    await rm(profile, { recursive: true, force: true, maxRetries: 5 });
}
process.exit();
