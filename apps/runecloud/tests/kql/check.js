// Checks RuneCloud's ready-made questions with Microsoft's own parser, against the columns in Microsoft's table reference.
//   npm i @kusto/language-service-next
//   KQL_OUT=/tmp/kql.json cargo test -p runecloud --features pretend --lib every_question
//   NODE_PATH=node_modules node check.js /tmp/kql.json
const fs = require('fs'), path = require('path'), at = path.dirname(require.resolve('@kusto/language-service-next/package.json'));
require(path.join(at, 'bridge.min.js')); require(path.join(at, 'Kusto.Language.Bridge.min.js'));
const K = Kusto.Language, S = K.Symbols, schema = JSON.parse(fs.readFileSync(path.join(__dirname, 'schema.json')));
const tables = Object.entries(schema).map(([n, c]) => new S.TableSymbol.$ctor7(n, '(' + c.map(([a, b]) => `['${a}']: ${b}`).join(', ') + ')', null));
const db = new S.DatabaseSymbol.$ctor1('logs', tables); const g = K.GlobalState.Default.WithDatabase(db);
let bad = 0; const all = JSON.parse(fs.readFileSync(process.argv[2]));
for (const [name, q] of all) { const c = K.KustoCode.ParseAndAnalyze(q, g); const d = c.GetDiagnostics(); for (let i = 0; i < d.Count; i++) { const x = d.getItem(i); if (x.Severity === 'Suggestion') continue; bad++; console.log(`${name}: ${x.Severity}: ${x.Message} at "${q.substr(x.Start, 50)}"`); } const r = c.ResultType; if (!r || !r.Columns || r.Columns.Count === 0) { bad++; console.log(`${name}: gives no columns`); } else if (process.env.SHOW) console.log(name, Array.from({ length: r.Columns.Count }, (_, i) => r.Columns.getItem(i).Name + ':' + r.Columns.getItem(i).Type.Name).join(', ')); }
console.log(`${all.length} questions, ${bad} problems`); process.exit(bad ? 1 : 0);
