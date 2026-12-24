import { useState, type FormEvent } from "react";
import { Plus, X } from "lucide-react";
import type { ExpressivenessLevel, MotionProfile } from "../../generated";
import { Button, Chip } from "../ui";
import { EXPRESSIVENESS_OPTIONS } from "./daDefaults";

export interface ExpressivenessAndMotionProps {
  detectedZones: string[];
  expressiveness: Record<string, ExpressivenessLevel>;
  onChangeExpressiveness: (zone: string, level: ExpressivenessLevel) => void;
  glossary: string[];
  onChangeGlossary: (next: string[]) => void;
  antiPatterns: string[];
  onChangeAntiPatterns: (next: string[]) => void;
  motionProfile: MotionProfile;
  onChangeMotionProfile: (next: MotionProfile) => void;
}

export function ExpressivenessAndMotion({
  detectedZones,
  expressiveness,
  onChangeExpressiveness,
  glossary,
  onChangeGlossary,
  antiPatterns,
  onChangeAntiPatterns,
  motionProfile,
  onChangeMotionProfile,
}: ExpressivenessAndMotionProps) {
  const [newZone, setNewZone] = useState("");
  const [glossaryInput, setGlossaryInput] = useState("");
  const [antiInput, setAntiInput] = useState("");

  function addChip(e: FormEvent, raw: string, list: string[], setList: (n: string[]) => void, clear: () => void) {
    e.preventDefault();
    const cleaned = raw.trim();
    if (cleaned && !list.includes(cleaned)) {
      setList([...list, cleaned]);
    }
    clear();
  }

  return (
    <div className="space-y-4">
      <section className="at-card space-y-3 rounded-[14px] p-4">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
            Budget d&apos;Expressivité par Zone
          </h3>
          <form
            onSubmit={(e) => {
              e.preventDefault();
              const z = newZone.trim();
              if (z && !(z in expressiveness)) {
                onChangeExpressiveness(z, "tactile_fast");
              }
              setNewZone("");
            }}
            className="flex items-center gap-1.5"
          >
            <input
              type="text"
              value={newZone}
              onChange={(e) => setNewZone(e.target.value)}
              placeholder="Ajouter une zone…"
              aria-label="Ajouter une zone"
              className="at-input w-36 px-2 py-1 text-[11px]"
            />
            <Button type="submit" variant="secondary" size="xs" aria-label="Ajouter la zone">
              <Plus className="h-3 w-3" aria-hidden="true" />
            </Button>
          </form>
        </div>

        {detectedZones.length === 0 ? (
          <p className="text-xs" style={{ color: "var(--text-low)" }}>
            Aucune zone détectée pour l&apos;instant. Ajoutez une zone ci-dessus pour piloter son budget.
          </p>
        ) : (
          <div className="space-y-2">
            {detectedZones.map((zone) => {
              const current = expressiveness[zone] ?? "tactile_fast";
              return (
                <div
                  key={zone}
                  className="flex flex-wrap items-center justify-between gap-2 rounded-[10px] border p-2.5"
                  style={{ backgroundColor: "var(--surface-s1)", borderColor: "var(--outline-low)" }}
                >
                  <span className="font-mono-code text-xs font-semibold" style={{ color: "var(--text-high)" }}>
                    {zone}
                  </span>
                  <div role="group" aria-label={`Expressivité ${zone}`} className="flex flex-wrap gap-1">
                    {EXPRESSIVENESS_OPTIONS.map((opt) => {
                      const active = current === opt.value;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          aria-pressed={active}
                          title={opt.hint}
                          onClick={() => onChangeExpressiveness(zone, opt.value)}
                          className="cursor-pointer rounded-[7px] border px-2 py-0.5 text-[10px] font-medium"
                          style={{
                            backgroundColor: active ? "var(--brand-tint)" : "var(--surface-s0)",
                            borderColor: active ? "var(--brand-border)" : "var(--outline-low)",
                            color: active ? "var(--brand-text)" : "var(--text-med)",
                          }}
                        >
                          {opt.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <ChipEditor
          title="Glossaire canonique"
          placeholder="Ex: Surface, Devis, Espace…"
          ariaLabel="Ajouter un terme au glossaire"
          items={glossary}
          value={glossaryInput}
          tone="success"
          onChange={setGlossaryInput}
          onSubmit={(e) => addChip(e, glossaryInput, glossary, onChangeGlossary, () => setGlossaryInput(""))}
          onRemove={(item) => onChangeGlossary(glossary.filter((x) => x !== item))}
        />
        <ChipEditor
          title="Anti-patterns interdits"
          placeholder="Ex: Dégradés néon gratuits…"
          ariaLabel="Ajouter un anti-pattern"
          items={antiPatterns}
          value={antiInput}
          tone="danger"
          onChange={setAntiInput}
          onSubmit={(e) => addChip(e, antiInput, antiPatterns, onChangeAntiPatterns, () => setAntiInput(""))}
          onRemove={(item) => onChangeAntiPatterns(antiPatterns.filter((x) => x !== item))}
        />
      </div>

      <section className="at-card space-y-3 rounded-[14px] p-4">
        <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
          Profil Motion
        </h3>
        <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
          <label className="space-y-1 text-[11px]" style={{ color: "var(--text-med)" }}>
            <span>Style</span>
            <input
              type="text"
              value={motionProfile.style}
              onChange={(e) => onChangeMotionProfile({ ...motionProfile, style: e.target.value })}
              className="at-input w-full px-2.5 py-1 text-xs"
            />
          </label>
          <label className="space-y-1 text-[11px]" style={{ color: "var(--text-med)" }}>
            <span>duration_ms_min</span>
            <input
              type="number"
              min={0}
              max={2000}
              value={motionProfile.duration_ms_min}
              onChange={(e) => onChangeMotionProfile({ ...motionProfile, duration_ms_min: Number(e.target.value) || 0 })}
              className="at-input w-full px-2.5 py-1 text-xs font-mono-code"
            />
          </label>
          <label className="space-y-1 text-[11px]" style={{ color: "var(--text-med)" }}>
            <span>duration_ms_max</span>
            <input
              type="number"
              min={0}
              max={5000}
              value={motionProfile.duration_ms_max}
              onChange={(e) => onChangeMotionProfile({ ...motionProfile, duration_ms_max: Number(e.target.value) || 0 })}
              className="at-input w-full px-2.5 py-1 text-xs font-mono-code"
            />
          </label>
        </div>
        <div className="flex flex-wrap gap-4 pt-1 text-xs" style={{ color: "var(--text-high)" }}>
          <label className="inline-flex cursor-pointer items-center gap-2">
            <input
              type="checkbox"
              checked={motionProfile.prefers_reduced_motion_fallback}
              onChange={(e) => onChangeMotionProfile({ ...motionProfile, prefers_reduced_motion_fallback: e.target.checked })}
            />
            <span>Fallback prefers-reduced-motion obligatoire</span>
          </label>
          <label className="inline-flex cursor-pointer items-center gap-2">
            <input
              type="checkbox"
              checked={motionProfile.allow_3d_depth}
              onChange={(e) => onChangeMotionProfile({ ...motionProfile, allow_3d_depth: e.target.checked })}
            />
            <span>Autoriser la profondeur 3D (allow_3d_depth)</span>
          </label>
        </div>
      </section>
    </div>
  );
}

function ChipEditor({
  title,
  placeholder,
  ariaLabel,
  items,
  value,
  tone,
  onChange,
  onSubmit,
  onRemove,
}: {
  title: string;
  placeholder: string;
  ariaLabel: string;
  items: string[];
  value: string;
  tone: "success" | "danger";
  onChange: (next: string) => void;
  onSubmit: (e: FormEvent) => void;
  onRemove: (item: string) => void;
}) {
  return (
    <section className="at-card space-y-2.5 rounded-[14px] p-4">
      <h3 className="text-xs font-semibold" style={{ color: "var(--text-high)" }}>
        {title}
      </h3>
      <form onSubmit={onSubmit} className="flex gap-1.5">
        <input
          type="text"
          value={value}
          onChange={(e) => onChange(e.target.value)}
          placeholder={placeholder}
          aria-label={ariaLabel}
          className="at-input flex-1 px-2.5 py-1 text-xs"
        />
        <Button type="submit" variant="secondary" size="xs" aria-label={`Ajouter à ${title}`}>
          <Plus className="h-3 w-3" aria-hidden="true" />
        </Button>
      </form>
      <div className="flex flex-wrap gap-1.5">
        {items.map((item) => (
          <Chip key={item} tone={tone} className="pr-1">
            <span>{item}</span>
            <button
              type="button"
              aria-label={`Supprimer ${item}`}
              onClick={() => onRemove(item)}
              className="ml-0.5 cursor-pointer rounded hover:opacity-75"
            >
              <X className="h-3 w-3" aria-hidden="true" />
            </button>
          </Chip>
        ))}
      </div>
    </section>
  );
}
