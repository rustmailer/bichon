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
import { useFormContext, useWatch } from "react-hook-form";
import { useTranslation } from "react-i18next";
import { RuleGroup } from "./rule-group";
import { FilterRuleEditor } from "./filter-rule-editor";
import { ExtensionPicker } from "./extension-picker";
import type { AccountFormValues } from "./schema";

/**
 * Fixed set of extensions the Pro extractor can read. The backend accepts
 * other values, but only PDF and DOCX currently have an extractor, so the UI
 * must not offer formats that would silently index nothing.
 */
const EXTRACTION_EXTENSIONS = ["pdf", "docx"] as const;

/**
 * Attachment extraction rules, driven by the surrounding react-hook-form
 * context. Reused by the IMAP account pages, the NoSync account dialog and
 * the import page so all three share one source of truth.
 */
export function ExtractionRulesSection() {
  const { t } = useTranslation();
  const { control, setValue } = useFormContext<AccountFormValues>();

  const extractionRules = useWatch({ control, name: "extraction_rules" });
  const extractionEnabled = extractionRules?.enabled ?? false;

  const toggleExtraction = (checked: boolean) => {
    if (checked) {
      setValue("extraction_rules", {
        enabled: true,
        extensions: { include: [...EXTRACTION_EXTENSIONS], exclude: [] },
        folders: { include: [], exclude: [] },
        attachment_names: { include: [], exclude: [] },
        senders: { include: [], exclude: [] },
      });
    } else {
      setValue("extraction_rules", undefined);
    }
  };

  return (
    <RuleGroup
      title={t("accounts.rules.extractionTitle", "Attachment Extraction")}
      description={t(
        "accounts.rules.extractionDesc",
        "When enabled, only attachments matching the rules below are extracted for full-text search. When disabled, attachment text is extracted for all attachments (default)."
      )}
      enabled={extractionEnabled}
      onToggle={toggleExtraction}
    >
      <ExtensionPicker
        path="extraction_rules.extensions.include"
        title={t("accounts.filters.extraction.extensions", "File Extensions")}
        help={t(
          "accounts.filters.extraction.extensionsHelp",
          "Only attachments in the selected formats have their text extracted for full-text search."
        )}
        options={EXTRACTION_EXTENSIONS}
      />
      <FilterRuleEditor
        path="extraction_rules.folders"
        title={t("accounts.filters.extraction.folders", "Folders")}
        help={t(
          "accounts.filters.extraction.foldersHelp",
          "Only extract attachments from emails in folders matching these patterns."
        )}
      />
      <FilterRuleEditor
        path="extraction_rules.attachment_names"
        title={t("accounts.filters.extraction.attachmentNames", "Attachment Names")}
        help={t(
          "accounts.filters.extraction.attachmentNamesHelp",
          "Only extract attachments whose filename matches these patterns."
        )}
      />
      <FilterRuleEditor
        path="extraction_rules.senders"
        title={t("accounts.filters.extraction.senders", "Senders")}
        help={t(
          "accounts.filters.extraction.sendersHelp",
          "Only extract attachments from senders matching these patterns."
        )}
      />
    </RuleGroup>
  );
}
