import { save } from "@tauri-apps/plugin-dialog";
import { writeTextFile } from "@tauri-apps/plugin-fs";

/**
 * Saves JSON through native desktop APIs. Blob URL downloads are not reliable
 * in WKWebView and can be cancelled with NSURLErrorDomain -999.
 */
export async function saveJsonFile(
  value: unknown,
  filename: string,
): Promise<"saved" | "cancelled"> {
  const path = await save({
    defaultPath: filename,
    filters: [{ name: "JSON", extensions: ["json"] }],
    title: "Save JSON export",
  });

  if (path === null) {
    return "cancelled";
  }

  await writeTextFile(path, `${JSON.stringify(value, null, 2)}\n`);
  return "saved";
}
