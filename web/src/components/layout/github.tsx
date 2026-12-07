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


import React, { useEffect, useState } from "react";
import { GitHubLogoIcon } from "@radix-ui/react-icons";
import { Star } from "lucide-react";
import { useTranslation } from "react-i18next";
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from "@/components/ui/tooltip";
import { useEdition } from "@/hooks/use-edition";

interface GithubLinkButtonProps {
  href?: string;
  repo?: string;
  size?: number;
}

const CACHE_KEY = "github_stars_cache";
const CACHE_TTL = 6 * 60 * 60 * 1000; // 6 hours

interface StarsCache {
  stars: number;
  fetchedAt: number;
}

function getCachedStars(repo: string): number | null {
  try {
    const raw = localStorage.getItem(`${CACHE_KEY}_${repo}`);
    if (!raw) return null;
    const cache: StarsCache = JSON.parse(raw);
    if (Date.now() - cache.fetchedAt > CACHE_TTL) return null;
    return cache.stars;
  } catch {
    return null;
  }
}

function setCachedStars(repo: string, stars: number) {
  try {
    localStorage.setItem(
      `${CACHE_KEY}_${repo}`,
      JSON.stringify({ stars, fetchedAt: Date.now() })
    );
  } catch { }
}

export const GithubLinkButton: React.FC<GithubLinkButtonProps> = ({
  href = "https://github.com/rustmailer/bichon",
  repo = "rustmailer/bichon",
  size = 18,
}) => {
  const { t } = useTranslation();
  const label = t("common.view_on_github_button");
  const { isLoading: editionLoading, checkUpdates } = useEdition();
  const [stars, setStars] = useState<number | null>(() => getCachedStars(repo));

  useEffect(() => {
    // Wait for `/features` before deciding: a Pro administrator turning update
    // checks off must stop this request too, not just the server-side check.
    if (editionLoading || !checkUpdates) return;
    if (stars !== null) return; // already have cached value, skip fetch
    fetch(`https://api.github.com/repos/${repo}`)
      .then(res => res.json())
      .then(data => {
        const count = data.stargazers_count;
        if (typeof count === "number") {
          setStars(count);
          setCachedStars(repo, count);
        }
      })
      .catch(() => { });
  }, [repo, editionLoading, checkUpdates, stars]);

  return (
    <Tooltip>
      <TooltipTrigger asChild>
        <a
          href={href}
          target="_blank"
          rel="noopener noreferrer"
          aria-label={label}
          className="inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-muted-foreground hover:text-foreground hover:bg-muted transition-colors text-xs font-medium"
        >
          <GitHubLogoIcon style={{ width: size, height: size }} />
          {checkUpdates && stars !== null && (
            <>
              <Star className="h-3 w-3 fill-current" />
              <span>{stars >= 1000 ? `${(stars / 1000).toFixed(1)}k` : stars}</span>
            </>
          )}
        </a>
      </TooltipTrigger>
      <TooltipContent side="bottom">{label}</TooltipContent>
    </Tooltip>
  );
};