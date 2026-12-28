#!/usr/bin/env node
import path from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = path.resolve(__dirname, "..");
const LOCALES_DIR = path.join(ROOT, "src", "i18n", "locales");

// Add new locale directory names here when registering a language.
const LOCALES = ["en", "fil-PH", "_template"];
const NAMESPACES = ["shell", "welcome", "editor", "modals", "settings", "workspace"];

const EXPORT_NAME_BY_LOCALE = {
  en: (ns) => `en${capitalize(ns)}`,
  "fil-PH": (ns) => `filPH${capitalize(ns)}`,
  _template: (ns) => `template${capitalize(ns)}`,
};

function capitalize(str) {
  return str.charAt(0).toUpperCase() + str.slice(1);
}

function extractPlaceholders(value) {
  const matches = value.match(/\{(\w+)\}/g) ?? [];
  return [...new Set(matches)].sort().join(",");
}

async function loadNamespace(locale, ns) {
  const filePath = path.join(LOCALES_DIR, locale, `${ns}.ts`);
  const mod = await import(pathToFileURL(filePath).href);
  const expectedExport = EXPORT_NAME_BY_LOCALE[locale]?.(ns);
  if (expectedExport && mod[expectedExport] && typeof mod[expectedExport] === "object") {
    return mod[expectedExport];
  }
  const firstObject = Object.values(mod).find(
    (value) => value && typeof value === "object" && !Array.isArray(value),
  );
  if (!firstObject) {
    throw new Error(`No dictionary object exported from ${locale}/${ns}.ts`);
  }
  return firstObject;
}

async function main() {
  const errors = [];
  const summary = [];
  let totalKeys = 0;

  for (const ns of NAMESPACES) {
    const dicts = {};
    for (const locale of LOCALES) {
      try {
        dicts[locale] = await loadNamespace(locale, ns);
      } catch (err) {
        errors.push(`[${locale}/${ns}] Failed to load: ${err.message}`);
      }
    }

    const enDict = dicts.en;
    if (!enDict) continue;

    const enKeys = Object.keys(enDict);
    totalKeys += enKeys.length;
    summary.push({ ns, count: enKeys.length });

    for (const key of enKeys) {
      const value = enDict[key];
      if (typeof value !== "string" || value.trim().length === 0) {
        errors.push(`[en/${ns}] Empty or non-string value for "${key}"`);
      } else if (value.includes("\u2014")) {
        errors.push(`[en/${ns}] Em dash (U+2014) found in "${key}"`);
      }
    }

    for (const locale of LOCALES) {
      if (locale === "en" || !dicts[locale]) continue;
      const target = dicts[locale];
      const targetKeys = Object.keys(target);
      const enKeySet = new Set(enKeys);
      const targetKeySet = new Set(targetKeys);

      for (const key of enKeys) {
        if (!targetKeySet.has(key)) {
          errors.push(`[${locale}/${ns}] Missing key "${key}"`);
          continue;
        }
        const value = target[key];
        if (typeof value !== "string" || value.trim().length === 0) {
          errors.push(`[${locale}/${ns}] Empty or non-string value for "${key}"`);
          continue;
        }
        if (value.includes("\u2014")) {
          errors.push(`[${locale}/${ns}] Em dash (U+2014) found in "${key}"`);
        }
        const expectedVars = extractPlaceholders(enDict[key]);
        const actualVars = extractPlaceholders(value);
        if (expectedVars !== actualVars) {
          errors.push(
            `[${locale}/${ns}] Placeholder mismatch in "${key}": expected {${expectedVars}}, got {${actualVars}}`,
          );
        }
      }

      for (const key of targetKeys) {
        if (!enKeySet.has(key)) {
          errors.push(`[${locale}/${ns}] Extra key "${key}" not present in en/${ns}.ts`);
        }
      }
    }
  }

  console.log("Ensemble i18n Namespace Summary");
  console.log("--------------------------------");
  for (const row of summary) {
    console.log(`  ${row.ns.padEnd(12)} ${String(row.count).padStart(5)} keys`);
  }
  console.log("--------------------------------");
  console.log(`  ${"TOTAL".padEnd(12)} ${String(totalKeys).padStart(5)} keys (${LOCALES.join(", ")})`);

  if (errors.length > 0) {
    console.error(`\nFAIL: ${errors.length} i18n issue(s) detected:\n`);
    for (const issue of errors) {
      console.error(`  - ${issue}`);
    }
    process.exit(1);
  }

  console.log("\nPASS: 100% key parity, placeholders matched, zero empty strings, zero em dashes.");
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
