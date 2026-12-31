const SERVICE_NOTICES = [
  {
    name: "Spotify®",
    owner: "Spotify AB",
    note: "Spotify and the Spotify Extended / Standard Streaming History export formats are trademarks or products of Spotify AB. ListenLog is an independent tool and is not affiliated with, endorsed by, or sponsored by Spotify AB.",
  },
  {
    name: "YouTube Music™ & Google Takeout",
    owner: "Google LLC",
    note: "YouTube, YouTube Music, and Google Takeout are trademarks of Google LLC. ListenLog parses user-exported Takeout archives locally and has no affiliation with Google LLC.",
  },
  {
    name: "Last.fm",
    owner: "Last.fm Ltd. / Paramount Global",
    note: "Last.fm is a registered trademark of Last.fm Ltd. API synchronization uses your own user-supplied credentials in accordance with Last.fm's API terms. ListenLog is not endorsed by or affiliated with Last.fm.",
  },
  {
    name: "ListenBrainz & MusicBrainz",
    owner: "MetaBrainz Foundation",
    note: "ListenBrainz and MusicBrainz are projects of the MetaBrainz Foundation. ListenLog implements open ListenBrainz-compatible import, export, and scrobble APIs independently.",
  },
  {
    name: "Koito & Aurral",
    owner: "Respective open-source authors",
    note: "Koito and Aurral are independent open-source music history projects. Compatibility presets and archive formats are provided for interoperability with your self-hosted tools.",
  },
];

export function SettingsNotices() {
  return (
    <div className="flex flex-col gap-4">
      <section className="p-5 panel flex flex-col gap-2.5">
        <h2 className="section-label m-0">Trademarks &amp; Service Notices</h2>
        <p className="text-xs text-muted m-0">
          All product names, service names, and trademarks referenced in ListenLog are the property
          of their respective owners. Use of these names is strictly for identifying data formats
          and interoperability targets and does not imply endorsement or partnership.
        </p>
      </section>

      <section className="p-5 panel flex flex-col gap-3">
        <h3 className="section-label m-0">Iconography &amp; Visual Marks</h3>
        <p className="text-xs text-muted m-0">
          Service badges throughout ListenLog use original, minimalist geometric SVG glyphs created
          specifically for ListenLog rather than official proprietary brand logos, ensuring crisp
          monochrome/accent rendering and clear trademark boundaries.
        </p>
      </section>

      <section className="p-5 panel flex flex-col divide-y divide-border-subtle">
        {SERVICE_NOTICES.map((item) => (
          <div key={item.name} className="py-3 first:pt-0 last:pb-0 flex flex-col gap-1">
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <span className="text-sm font-medium text-ink">{item.name}</span>
              <span className="tabular text-xs text-muted">{item.owner}</span>
            </div>
            <p className="text-xs text-muted m-0">{item.note}</p>
          </div>
        ))}
      </section>
    </div>
  );
}
