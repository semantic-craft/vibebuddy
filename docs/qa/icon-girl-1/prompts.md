# Imagegen 提示与来源

使用内置 imagegen，两次编辑生成；未使用 API key 或 CLI fallback。原始输出保存在 Resources/Artwork/，尺寸生成脚本只做高质量缩放和 PNG/icns 打包，不重画或改色。

## 彩色头像

输入：VibeBuddyMacApp/Sources/Assets.xcassets/AppIcon.appiconset/icon_1024.png（只读风格参照）与本仓库旧 Resources/AppIcon-1024.png（修改前的石板蓝白猫）。保留既有 VibeBuddy MIT 归属；未修改或删除 VibeBuddy。

提示：

Use case: logo-brand. Create one final 1024x1024 macOS app icon for Sonori. Reference 1 is VibeBuddy's friendly white cat silhouette, reference 2 is Sonori's existing slate-blue icon tile. Redesign the CAT as a recognizably HUMAN LITTLE GIRL mascot head with simple ivory-white rounded bob hair and a few bold rounded bangs, warm pale peach face, two dark slate oval eyes and tiny gentle smile. She wears prominent white CAT-EAR over-ear HEADPHONES with muted dusty pink inner ears and slate-blue ear cushions. Head only, no body, no text. Preserve friendly compact round cat-like outline and Sonori's calm listening identity. Clean flat vector-like large simple shapes, warm understated charm, crisp edges, no tiny details, no sparkles, no music notes, no mic, no green anywhere. Center head at about 68% canvas size inside a slate-blue (#4A5C7A) macOS rounded-square tile inset 4% from all edges, 20% corner radius, with genuine transparent outside corners. Restrained nearly flat shading only, excellent recognizability at 16 and 32 px. Single icon only, no presentation sheet, no mockup, no watermark.

## 单色 template

输入：上一张生成的彩色头像。transparent_background=true。

Edit the provided Sonori girl icon into its companion macOS menu bar TEMPLATE glyph. Preserve the SAME recognizable girl's cat ears, rounded bob with bold center bangs, headphones and oval face. Output ONE centered solid BLACK glyph with genuinely TRANSPARENT negative space and background. Remove the entire blue square tile. Absolutely no white or grey fills, no shading, no color, no background, no text, no border, no mockup. Design specifically for only 17x17 pt: use a strong simple black outer head/bob silhouette with two broad triangular cat ears and chunky rounded headphone earcups; face is a broad transparent cutout below a 3-lobed black fringe, containing just two small black oval eyes and a tiny black smile. Ear interiors can be transparent triangular holes. Remove blush, subtle hair strands and headphone band internal lines. Simplify boldly for tiny legibility, few large shapes only. Occupy 90% of square canvas with equal margins, fully visible ears and headphones. Real alpha transparency, including face cutout. 1024 square output.

工具实际输出两张 1254×1254 PNG，已保留原始 alpha。打包缩放得到 1024 主图及完整 iconset；menu template 含 17/34 像素两档。生成图不是 GUI 截图。
