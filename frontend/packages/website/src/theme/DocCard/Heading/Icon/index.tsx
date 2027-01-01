import React, { type ReactNode } from "react";
import Icon from "@theme-original/DocCard/Heading/Icon";
import type IconType from "@theme/DocCard/Heading/Icon";
import type { WrapperProps } from "@docusaurus/types";

type Props = WrapperProps<typeof IconType>;

/**
 * The icon of a doc's card. A doc that has a logo (`sidebar_class_name:
 * doc-logo doc-logo--rust`) shows it in place of the default page icon: the
 * class is on the card too, and custom.css draws the mark from it.
 */
export default function IconWrapper(props: Props): ReactNode {
  const hasLogo = props.item.className?.split(" ").includes("doc-logo");

  return (
    <Icon
      {...props}
      icon={hasLogo ? <span className="doc-logo__mark" aria-hidden="true" /> : props.icon}
    />
  );
}
