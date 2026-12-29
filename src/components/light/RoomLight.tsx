import type { Room } from "./useLight";

/** The wall behind a section and the light that falls on it (styles/light.css). It is only a
 *  picture: the state it shows is read from `data-light` on an element around it, and is always
 *  said in words elsewhere. Another section has a light of its own (`key`): it comes up at its
 *  place instead of travelling across the wall behind words that are already read. */
export function RoomLight(props: { room: Room }) {
  return (
    <div aria-hidden className="room" data-room={props.room}>
      <div key={props.room} className="room-day">
        <div className="room-light">
          <i className="room-pane room-pane-cool" />
          <i className="room-pane room-pane-warm" />
        </div>
      </div>
    </div>
  );
}
