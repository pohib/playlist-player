// Порт Matching.swift: сопоставление треков по исполнителю/названию/длительности
export const TrackMatcher = {
  fold(s) {
    return s.toLowerCase().replace(/ё/g, 'е').normalize('NFD').replace(/[\u0300-\u036f]/g, '').replace(/[^\p{L}\p{N}]+/gu, '');
  },
  stripFeat(s) { return s.replace(/\s(feat|ft)\.?\s.*$/i, ''); },
  relaxedTitle(s) { return this.fold(this.stripFeat(s.replace(/[(\[][^)\]]*[)\]]/g, ' '))); },
  primaryArtist(s) { return this.fold(this.stripFeat(s.split(/[,&;/]/)[0] ?? s)); },
  strictKey(artist, title) { return this.fold(artist) + '|' + this.fold(title); },
  relaxedKey(artist, title) { return this.primaryArtist(artist) + '|' + this.relaxedTitle(title); },
  close(a, b, tol) { return a === 0 || b <= 0 || Math.abs(a - b) <= tol; },
  fromFilename(path) {
    const name = path.split(/[\\/]/).pop().replace(/\.[^.]+$/, '');
    const parts = name.split(' - ');
    return parts.length >= 2 ? { artist: parts[0].trim(), title: parts.slice(1).join(' - ').trim() } : { artist: '', title: name };
  },
};
