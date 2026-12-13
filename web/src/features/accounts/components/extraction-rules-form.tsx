//
// Copyright (c) 2025-2026 rustmailer.com (https://rustmailer.com)
//
// This file is part of the Bichon Email Archiving Project
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <http://www.gnu.org/licenses/>.
import { useEffect } from "react";
import { FormProvider, useForm, useWatch } from "react-hook-form";
import type { ExtractionRules } from "@/api/account/api";
import { useEdition } from "@/hooks/use-edition";
import { ExtractionRulesSection } from "./extraction-rules-section";

interface ExtractionRulesFormProps {
  value?: ExtractionRules;
  onChange: (value: ExtractionRules | undefined) => void;
  /** Remount the form when the edited account changes. */
  resetKey?: string | number;
}

/**
 * Controlled wrapper around {@link ExtractionRulesSection}. The IMAP pages
 * already own an `AccountFormValues` form; the NoSync dialog and the import
 * page do not, so this component gives them a tiny standalone form and
 * reports every change back through `onChange`.
 */
export function ExtractionRulesForm({
  value,
  onChange,
  resetKey,
}: ExtractionRulesFormProps) {
  const { isPro, isLoading } = useEdition();
  const form = useForm<{ extraction_rules?: ExtractionRules }>({
    defaultValues: { extraction_rules: value },
    mode: "onChange",
  });
  const watched = useWatch({ control: form.control, name: "extraction_rules" });
  const serialized = JSON.stringify(watched ?? null);

  // Only react to value changes: `onChange` is usually an inline callback and
  // must not retrigger this effect on every parent render.
  useEffect(() => {
    onChange(watched);
  }, [serialized, resetKey]); // eslint-disable-line react-hooks/exhaustive-deps

  if (isLoading || !isPro) return null;

  return (
    <FormProvider {...form}>
      <ExtractionRulesSection />
    </FormProvider>
  );
}
