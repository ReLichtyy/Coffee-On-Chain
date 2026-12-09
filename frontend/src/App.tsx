import { AppRouter } from './routes/AppRouter'
import { RootLayout } from './routes/RootLayout'

// App root: shared providers (RootLayout) around the router, which picks the page.
export default function App() {
  return (
    <RootLayout>
      <AppRouter />
    </RootLayout>
  )
}