@Entry
@Component
struct Index {
  build() {
    Stack() {
      XComponent({ id: 'girabrani', type: XComponentType.SURFACE, libraryname: 'entry' })
        .width('100%')
        .height('100%')
        .focusable(true)
    }
    .width('100%')
    .height('100%')
  }
}
