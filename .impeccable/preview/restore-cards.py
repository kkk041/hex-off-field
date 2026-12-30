from pathlib import Path
p=Path('frontend/src/HexLibrary.jsx');s=p.read_text(encoding='utf-8').replace('<HexEmblem card={c} plain />', '<HexCardAuthor card={c} /><HexEmblem card={c} />');p.write_text(s,encoding='utf-8')
