import { useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowLeftRight, Upload } from "lucide-react";
import "./workspace.css";

export default function Layout() {
  const [files, setFiles] = useState<string[]>([]);
  const [error, setError] = useState("");
  const input = useRef<HTMLInputElement>(null);
  async function selectFiles() {
    if (!isTauri()) { input.current?.click(); return; }
    try {
      const paths = await open({ multiple: true, directory: false, title: "Select media files" });
      if (paths) setFiles(Array.isArray(paths) ? paths : [paths]);
    } catch (reason) { setError(String(reason)); }
  }
  return <div className="workspace dark">
    <aside className="sidebar"><div className="brand"><ArrowLeftRight size={20} />zconv</div></aside>
    <main className="page-content"><section className="page converter-page">
      <input ref={input} type="file" multiple className="file-input" aria-label="Select media files" onChange={event => setFiles(Array.from(event.target.files ?? []).map(file => file.name))} />
      <button type="button" className={`drop-zone${files.length ? "" : " empty"}`} onClick={() => void selectFiles()}><Upload size={48} /><span>Select media files</span></button>
      {error && <p role="alert" className="notice">{error}</p>}
      {files.length > 0 && <section className="file-panel"><div className="panel-heading"><h2>{files.length} files</h2></div><ul className="file-list">{files.map((file, index) => <li key={`${file}-${index}`}>{file.split(/[\\/]/).pop()}</li>)}</ul></section>}
    </section></main>
  </div>;
}
