# Ensemble AO3 Studio Agent Rules (Coming Soon Preview)

- Treat Ensemble's running MCP workspace (`get_project_summary`, `get_chapter`, `get_lore_data`) as the live source of truth rather than relying solely on harness memory.
- Load the matching `ensemble-*` skill (`ensemble-studio`, `ensemble-canon-research`, `ensemble-crackfic-oneshot`, `ensemble-original-worldbuilding`, `ensemble-mature-gore`, `ensemble-mature-relationships`, `ensemble-shipping-guidelines`, `ensemble-localization`, `ensemble-rtl-cjk`, `ensemble-gender-orientations`, `ensemble-reader-evaluation`) before drafting or editing `.ao3proj` chapters.
- Respect `Ask before write` and `Read-only` modes without retry loops when a write is denied.
- Keep `#workskin` styling in `workskin.css` and avoid raw inline `style=` attributes in chapter prose.
