/** 收藏、改編與貼紙的次數：只有數字，沒有誰。 */
export function Counts({ saves, remixes, stickers }: { saves: number; remixes?: number; stickers?: number }) {
  return (
    <span className="com-counts">
      <span aria-label={`${saves} 次收藏`}>收藏 {saves}</span>
      {remixes !== undefined && <span aria-label={`${remixes} 次改編`}>改編 {remixes}</span>}
      {stickers !== undefined && <span aria-label={`${stickers} 張貼紙`} title="其他老師給這份學習單的貼紙">貼紙 {stickers}</span>}
    </span>
  );
}
