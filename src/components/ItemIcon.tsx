import { useEffect, useState } from "react";
import type { IconType } from "react-icons";
import {
  SiAdminer,
  SiAngular,
  SiApache,
  SiAstro,
  SiDocker,
  SiDjango,
  SiElasticsearch,
  SiFastapi,
  SiMariadb,
  SiMinio,
  SiMongodb,
  SiMysql,
  SiNextdotjs,
  SiNginx,
  SiNuxt,
  SiOpensearch,
  SiPodman,
  SiPostgresql,
  SiRabbitmq,
  SiRedis,
  SiSqlite,
  SiSvelte,
  SiVite,
} from "react-icons/si";
import type { Item } from "../types";

// Monochrome brand marks drawn in white on the existing coloured tile. Keep
// keys in sync with the adapter `icon()` values and the Docker image mapper.
const BRAND_ICONS: Record<string, IconType> = {
  nextjs: SiNextdotjs,
  vite: SiVite,
  nuxt: SiNuxt,
  astro: SiAstro,
  angular: SiAngular,
  django: SiDjango,
  fastapi: SiFastapi,
  sveltekit: SiSvelte,
  docker: SiDocker,
  podman: SiPodman,
  postgres: SiPostgresql,
  mysql: SiMysql,
  mariadb: SiMariadb,
  mongo: SiMongodb,
  redis: SiRedis,
  nginx: SiNginx,
  apache: SiApache,
  elasticsearch: SiElasticsearch,
  opensearch: SiOpensearch,
  rabbitmq: SiRabbitmq,
  sqlite: SiSqlite,
  minio: SiMinio,
  adminer: SiAdminer,
};

export function ItemIcon({ item }: { item: Item }) {
  const [imageFailed, setImageFailed] = useState(false);
  useEffect(() => setImageFailed(false), [item.icon_data]);

  if (item.icon_data && !imageFailed) {
    return (
      <span className="ui-icon ui-icon-custom" aria-hidden="true">
        <img src={item.icon_data} alt="" onError={() => setImageFailed(true)} />
      </span>
    );
  }

  const Brand = BRAND_ICONS[item.icon];
  return (
    <span className={`ui-icon ui-icon-${item.icon}`} aria-hidden="true">
      {Brand ? <Brand size={17} /> : item.icon.slice(0, 1).toUpperCase()}
    </span>
  );
}
