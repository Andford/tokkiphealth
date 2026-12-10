// When this Windows no longer gets security updates (or soon won't, or only
// with ESU), a banner says so plainly, with a way to Windows Update.

import { useEffect, useState } from "preact/hooks";
import { windowsUpdateOpen, windowsVersion } from "../core/api";
import { support, supportText } from "../core/winver";
import { t } from "../i18n/i18n";
import { Icon } from "./Icon";

export function WindowsBanner() {
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    void windowsVersion().then((v) => setText(supportText(v, support(v))));
  }, []);
  if (!text) return null;
  return (
    <div class="banner">
      <Icon name="warning" />
      <p>{text}</p>
      <button class="btn tonal" onClick={() => void windowsUpdateOpen()}>
        {t("Open Windows Update")}
      </button>
    </div>
  );
}
